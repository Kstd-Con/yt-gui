use crate::db;
use crate::models::{DownloadRecord, Settings, VideoMeta};
use crate::tools;
use rusqlite::Connection;
use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const EVT_UPDATE: &str = "download://update";
pub const EVT_TOOL: &str = "tool://install";
pub const EVT_PROBE_START: &str = "probe://start";
pub const EVT_PROBE_ITEM: &str = "probe://item";

pub struct Engine {
    me: Weak<Engine>,
    pub db: Mutex<Connection>,
    pub settings: Mutex<Settings>,
    queue: Mutex<VecDeque<String>>,
    running: Mutex<usize>,
    limit: AtomicUsize,
    canceled: Mutex<HashSet<String>>,
    app: AppHandle,
    bin_dir: PathBuf,
}

impl Engine {
    pub fn new(conn: Connection, settings: Settings, app: AppHandle, bin_dir: PathBuf) -> Arc<Self> {
        let limit = settings.concurrency.clamp(1, 8) as usize;
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            db: Mutex::new(conn),
            settings: Mutex::new(settings),
            queue: Mutex::new(VecDeque::new()),
            running: Mutex::new(0),
            limit: AtomicUsize::new(limit),
            canceled: Mutex::new(HashSet::new()),
            app,
            bin_dir,
        })
    }

    pub fn settings_snapshot(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    /// 失败日志落在数据目录下的 logs/，方便远程排查（yt-dlp 的 Errno 22 不带路径）
    fn logs_dir(&self) -> PathBuf {
        self.bin_dir
            .parent()
            .map(|p| p.join("logs"))
            .unwrap_or_else(|| PathBuf::from("logs"))
    }

    pub fn log_path(&self, id: &str) -> PathBuf {
        self.logs_dir().join(format!("{id}.log"))
    }

    fn write_log(&self, id: &str, body: &str) {
        let dir = self.logs_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(format!("{id}.log")), body);
    }

    pub fn ytdlp_bin(&self) -> Result<PathBuf, String> {
        let s = self.settings_snapshot();
        tools::locate("yt-dlp", &s.ytdlp_path)
            .or_else(|| {
                let p = self.local_bin();
                p.is_file().then_some(p)
            })
            .ok_or_else(|| "yt-dlp 未安装：请到「设置」一键获取或指定路径".to_string())
    }

    pub fn local_bin(&self) -> PathBuf {
        self.bin_dir.join(tools::binary_name())
    }

    /// 应用自带目录里的 ffmpeg（一键安装解压到这里）
    pub fn local_ffmpeg(&self) -> PathBuf {
        self.bin_dir.join(tools::ffmpeg_bin_name())
    }

    /// 是否有任务在跑（更新二进制前必须确认，否则 Windows 上文件被占用）
    pub fn busy(&self) -> bool {
        let running = *self.running.lock().unwrap();
        let queued = self.queue.lock().unwrap().len();
        running > 0 || queued > 0
    }

    pub fn ffmpeg_path(&self) -> String {
        let s = self.settings_snapshot();
        tools::locate("ffmpeg", &s.ffmpeg_path)
            .or_else(|| {
                let p = self.local_ffmpeg();
                p.is_file().then_some(p)
            })
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default()
    }

    pub fn enqueue(&self, ids: Vec<String>) {
        {
            let mut q = self.queue.lock().unwrap();
            for id in ids {
                q.push_back(id);
            }
        }
        self.pump();
    }

    pub fn set_limit(&self, n: u32) {
        self.limit.store(n.clamp(1, 8) as usize, Ordering::SeqCst);
        self.pump();
    }

    pub fn cancel(&self, id: &str) {
        self.canceled.lock().unwrap().insert(id.to_string());
    }

    fn is_canceled(&self, id: &str) -> bool {
        self.canceled.lock().unwrap().contains(id)
    }

    fn emit_record(&self, id: &str) {
        let conn = self.db.lock().unwrap();
        if let Ok(Some(rec)) = db::get(&conn, id) {
            let _ = self.app.emit(EVT_UPDATE, rec);
        }
    }

    /// 调度泵：保持 running <= limit 持续取队列
    pub fn pump(&self) {
        let Some(arc) = self.me.upgrade() else {
            return;
        };
        loop {
            let limit = self.limit.load(Ordering::SeqCst);
            {
                let mut running = self.running.lock().unwrap();
                if *running >= limit {
                    break;
                }
                let id = {
                    let mut q = self.queue.lock().unwrap();
                    match q.pop_front() {
                        Some(id) => id,
                        None => break,
                    }
                };
                *running += 1;
                drop(running);

                let eng = Arc::clone(&arc);
                std::thread::spawn(move || {
                    eng.run_job(&id);
                    {
                        let mut r = eng.running.lock().unwrap();
                        *r = r.saturating_sub(1);
                    }
                    eng.pump();
                });
            }
        }
    }

    fn record(&self, id: &str) -> Option<DownloadRecord> {
        let conn = self.db.lock().unwrap();
        db::get(&conn, id).ok().flatten()
    }

    fn set_state(&self, id: &str, status: &str) {
        {
            let conn = self.db.lock().unwrap();
            let _ = db::set_status(&conn, id, status);
        }
        self.emit_record(id);
    }

    fn run_job(&self, id: &str) {
        self.run_job_named(id, false);
    }

    /// `safe_name = true` 时用纯 `id` 作为文件名，绕开「标题里带特殊字符 / 路径过长」
    /// 导致 Windows 拒绝创建文件的情况（yt-dlp 会把它包成 Errno 22 Invalid argument）。
    fn run_job_named(&self, id: &str, safe_name: bool) {
        let Some(rec) = self.record(id) else { return };

        if self.canceled.lock().unwrap().remove(id) {
            self.set_state(id, "canceled");
            return;
        }

        let bin = match self.ytdlp_bin() {
            Ok(b) => b,
            Err(e) => {
                let conn = self.db.lock().unwrap();
                let _ = db::fail(&conn, id, &e);
                drop(conn);
                self.emit_record(id);
                return;
            }
        };

        self.set_state(id, "downloading");
        let settings = self.settings_snapshot();
        let dir = expand_path(&settings.download_dir);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            let conn = self.db.lock().unwrap();
            let _ = db::fail(&conn, id, &format!("无法创建下载目录: {e}"));
            drop(conn);
            self.emit_record(id);
            return;
        }

        let path_file = std::env::temp_dir().join(format!(
            "ytgui-{id}{}.path",
            if safe_name { "-safe" } else { "" }
        ));
        let _ = std::fs::remove_file(&path_file);

        let mut args = build_args(&rec.url, &dir, &settings, self, &path_file, safe_name);
        args.push(rec.url.clone());

        let mut cmd = Command::new(&bin);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        apply_env(&mut cmd, &settings.extra_args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let conn = self.db.lock().unwrap();
                let _ = db::fail(&conn, id, &format!("启动 yt-dlp 失败: {e}"));
                drop(conn);
                self.emit_record(id);
                return;
            }
        };

        let (tx, rx) = mpsc::channel::<(bool, String)>();
        let mut readers = Vec::new();
        if let Some(out) = child.stdout.take() {
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if tx.send((true, line)).is_err() {
                        break;
                    }
                }
            }));
        }
        if let Some(err) = child.stderr.take() {
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    if tx.send((false, line)).is_err() {
                        break;
                    }
                }
            }));
        }
        drop(tx);

        let mut stderr_tail: Vec<String> = Vec::new();
        let mut final_path: Option<String> = None;
        let mut last_merge: Option<String> = None;
        let mut last_emit = Instant::now();
        let mut killed = false;
        let mut progress_pct = 0.0_f64;

        macro_rules! handle_line {
            ($line:expr, $is_out:expr) => {{
                let line: String = $line;
                if !$is_out {
                    let l = line.trim();
                    if !l.is_empty() {
                        stderr_tail.push(l.to_string());
                        if stderr_tail.len() > 400 {
                            stderr_tail.remove(0);
                        }
                    }
                } else if let Some(rest) = line.trim().strip_prefix("__P__") {
                    let parts: Vec<&str> = rest.split('|').collect();
                    if parts.len() >= 4 {
                        let num = |s: &str| -> f64 {
                            let t = s.trim();
                            if t.is_empty() || t.eq_ignore_ascii_case("na") || t == "None" {
                                -1.0
                            } else {
                                t.parse::<f64>().unwrap_or(-1.0)
                            }
                        };
                        let done_b = num(parts[0]);
                        let mut total_b = num(parts[1]);
                        if total_b <= 0.0 {
                            total_b = num(parts[2]);
                        }
                        let speed_b = num(parts[3]);
                        let eta_s = if parts.len() > 4 { num(parts[4]) } else { -1.0 };

                        if total_b > 0.0 && done_b >= 0.0 {
                            progress_pct = (done_b / total_b * 100.0).clamp(0.0, 99.9);
                        }
                        let speed = if speed_b > 0.0 {
                            Some(format_speed(speed_b))
                        } else {
                            None
                        };
                        let eta = if eta_s > 0.0 {
                            Some(format_eta(eta_s))
                        } else {
                            None
                        };
                        {
                            let conn = self.db.lock().unwrap();
                            let _ = db::update_progress(
                                &conn,
                                id,
                                "downloading",
                                progress_pct,
                                speed.as_deref(),
                                eta.as_deref(),
                            );
                        }
                        if last_emit.elapsed() > Duration::from_millis(320) {
                            last_emit = Instant::now();
                            self.emit_record(id);
                        }
                    }
                } else if let Some(p) = line.trim().strip_prefix("__FILE__") {
                    final_path = Some(p.trim().to_string());
                } else if line.starts_with("[Merger]") || line.starts_with("[VideoConvertor]") {
                    let p = line
                        .split('"')
                        .nth(1)
                        .map(|s| s.to_string())
                        .or_else(|| line.split(" into ").nth(1).map(|s| s.trim().to_string()));
                    if p.is_some() {
                        last_merge = p;
                    }
                } else if let Some(p) = line.strip_prefix("[download] Destination: ") {
                    final_path = Some(p.trim().to_string());
                }
            }};
        }

        loop {
            match rx.recv_timeout(Duration::from_millis(120)) {
                Ok((is_out, line)) => handle_line!(line, is_out),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if !killed && self.is_canceled(id) {
                let _ = child.kill();
                killed = true;
            }
            if let Ok(Some(_)) = child.try_wait() {
                // 进程已退出，把管道里剩余的行读完
                while let Ok((is_out, line)) = rx.try_recv() {
                    handle_line!(line, is_out);
                }
                break;
            }
        }

        let status = child.wait();
        for t in readers {
            let _ = t.join();
        }

        // 优先读 print-to-file 的内容，其次回退到解析到的路径
        if let Ok(text) = std::fs::read_to_string(&path_file) {
            if let Some(p) = text.lines().last() {
                if !p.trim().is_empty() {
                    final_path = Some(p.trim().to_string());
                }
            }
            let _ = std::fs::remove_file(&path_file);
        }

        if killed || self.is_canceled(id) {
            self.canceled.lock().unwrap().remove(id);
            self.set_state(id, "canceled");
            return;
        }

        let ok = status.map(|s| s.success()).unwrap_or(false);
        if ok {
            let path = final_path
                .filter(|p| Path::new(p).is_file())
                .or_else(|| last_merge.filter(|p| Path::new(p).is_file()))
                .or_else(|| pick_latest_video(&dir, id));
            let size = path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .map(|m| m.len() as i64);
            let res = path.as_ref().and_then(|p| probe_resolution(Path::new(p)));
            {
                let conn = self.db.lock().unwrap();
                let _ = db::finish(&conn, id, path.as_deref(), size, res.as_deref());
            }
            self.emit_record(id);
        } else {
            let reason = stderr_tail
                .iter()
                .rev()
                .find(|l| l.starts_with("ERROR:") || l.contains("ERROR:"))
                .cloned()
                .or_else(|| stderr_tail.last().cloned())
                .unwrap_or_else(|| "下载失败（无详细日志）".into());
            let reason = reason.replace("ERROR: ", "");

            // Windows 上文件名/路径被系统拒绝时，yt-dlp 只会吐出这行不带路径的 Errno 22。
            // 换成纯 ID 命名一定可以创建文件，所以先自动重跑一次，别把失败直接摆给用户。
            if !safe_name && looks_like_path_error(&reason) {
                self.write_log(
                    id,
                    &format!(
                        "首次下载失败（疑似文件名/路径被拒绝），改用 ID 命名重试\n{reason}\n\n{}",
                        command_line(&bin, &args)
                    ),
                );
                self.run_job_named(id, true);
                return;
            }

            let hint = if safe_name && looks_like_path_error(&reason) {
                format!(
                    "{reason} —— 改用 ID 命名后仍然写不进文件，请检查下载目录权限、路径中的非法字符，或磁盘剩余空间"
                )
            } else {
                reason
            };
            self.write_log(
                id,
                &format!(
                    "{hint}\n\n{}\n\n--- yt-dlp 输出 ---\n{}",
                    command_line(&bin, &args),
                    stderr_tail.join("\n")
                ),
            );
            {
                let conn = self.db.lock().unwrap();
                let _ = db::fail(&conn, id, &hint);
            }
            self.emit_record(id);
        }
    }
}

/// Windows 上「文件/目录被系统拒绝」的几种典型文案（yt-dlp 会把路径吞掉只留这句）
fn looks_like_path_error(s: &str) -> bool {
    let low = s.to_lowercase();
    [
        "errno 22",
        "invalid argument",
        "unable to open for writing",
        "winerror 123",
        "errno 36",
        "file name too long",
        "filename, directory name, or volume label syntax is incorrect",
        "文件名、目录名或卷标语法不正确",
    ]
    .iter()
    .any(|k| low.contains(k))
}

fn command_line(bin: &Path, args: &[String]) -> String {
    let mut s = bin.to_string_lossy().to_string();
    for a in args {
        s.push(' ');
        if a.contains(' ') {
            s.push('"');
            s.push_str(a);
            s.push('"');
        } else {
            s.push_str(a);
        }
    }
    s
}

fn expand_path(p: &str) -> PathBuf {
    let p = p.trim();
    if let Some(rest) = p.strip_prefix("~/") {
        let home = std::env::var("HOME").unwrap_or_default();
        return PathBuf::from(format!("{home}/{rest}"));
    }
    PathBuf::from(p)
}

fn build_args(
    url: &str,
    dir: &Path,
    s: &Settings,
    eng: &Engine,
    path_file: &Path,
    safe_name: bool,
) -> Vec<String> {
    // 目录交给 --paths，模板里只放文件名：别让绝对路径参与 yt-dlp 的路径清洗。
    // 标题按字节截断 + --trim-filenames，一起压住总路径长度（Windows 260 字符上限）。
    // safe_name 用于兜底重试：纯 ID 命名，任何文件系统都不会拒绝。
    let out_tpl = if safe_name {
        "%(id)s.%(ext)s".to_string()
    } else {
        "%(title).80B [%(id)s].%(ext)s".to_string()
    };

    let fmt = match s.prefer.as_str() {
        "2160" => "bv*[height<=2160]+ba/b[height<=2160]/bv*+ba/b",
        "1080" => "bv*[height<=1080]+ba/b[height<=1080]/bv*+ba/b",
        "720" => "bv*[height<=720]+ba/b[height<=720]/bv*+ba/b",
        _ => "bv*+ba/b",
    };

    let mut a: Vec<String> = vec![
        "--newline".into(),
        "--no-color".into(),
        "--no-playlist".into(),
        "--no-simulate".into(),
        "--no-mtime".into(),
        "--concurrent-fragments".into(),
        "4".into(),
        "--retries".into(),
        "5".into(),
        "--fragment-retries".into(),
        "10".into(),
        "--merge-output-format".into(),
        "mp4/mkv".into(),
        "--progress-template".into(),
        "download:__P__%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s".into(),
        "-f".into(),
        fmt.to_string(),
        "--paths".into(),
        dir.to_string_lossy().to_string(),
        "--trim-filenames".into(),
        "100".into(),
        "-o".into(),
        out_tpl,
        "--print-to-file".into(),
        "after_move:%(filepath)s".into(),
        path_file.to_string_lossy().to_string(),
    ];

    if s.write_info_json {
        a.push("--write-info-json".into());
    }
    // 记不住 url 参数，这里仅用于占位避免未使用警告
    let _ = url;

    let ff = eng.ffmpeg_path();
    if !ff.is_empty() {
        a.push("--ffmpeg-location".into());
        a.push(ff);
    }

    match s.cookie_mode.as_str() {
        "browser" => {
            a.push("--cookies-from-browser".into());
            a.push(s.cookie_browser.clone());
        }
        "file" => {
            if !s.cookie_file.trim().is_empty() {
                a.push("--cookies".into());
                a.push(expand_path(&s.cookie_file).to_string_lossy().to_string());
            }
        }
        _ => {}
    }

    if !s.extra_args.trim().is_empty() {
        for part in s.extra_args.split_whitespace() {
            a.push(part.to_string());
        }
    }
    a
}

/// GUI 进程拿不到 shell 的 PATH 与代理变量，这里显式补全后再启动 yt-dlp
pub fn apply_env(cmd: &mut Command, extra_args: &str) {
    let mut dirs: Vec<PathBuf> = vec![
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/opt/local/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/bin"),
    ];
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        dirs.push(PathBuf::from(&home).join(".local").join("bin"));
        dirs.push(PathBuf::from(&home).join("bin"));
    }
    if let Ok(cur) = std::env::var("PATH") {
        for d in std::env::split_paths(&cur) {
            dirs.push(d);
        }
    }
    if let Ok(joined) = std::env::join_paths(&dirs) {
        cmd.env("PATH", joined);
    }

    let has_proxy_arg = extra_args
        .split_whitespace()
        .any(|a| a.starts_with("--proxy"));
    let has_env_proxy = ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
        .iter()
        .any(|k| std::env::var_os(k).is_some());
    if !has_proxy_arg && !has_env_proxy {
        if let Some(p) = tools::system_proxy() {
            cmd.env("HTTP_PROXY", &p)
                .env("HTTPS_PROXY", &p)
                .env("ALL_PROXY", &p);
        }
    }
}

pub fn log_probe(msg: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("ytgui-probe.log");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{msg}");
    }
}

/// 带总时长上限地执行子进程并收集输出。
/// 阻塞式 `Command::output()` 没有超时，站点卡住时可能永远不返回，这里显式 kill。
fn run_capture(
    mut cmd: Command,
    timeout: Duration,
) -> Result<(bool, Vec<u8>, Vec<u8>), String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("调用 yt-dlp 失败: {e}"))?;

    let out_buf = Arc::new(Mutex::new(Vec::<u8>::new()));
    let err_buf = Arc::new(Mutex::new(Vec::<u8>::new()));
    let mut readers = Vec::new();
    if let Some(mut o) = child.stdout.take() {
        let buf = Arc::clone(&out_buf);
        readers.push(std::thread::spawn(move || {
            use std::io::Read;
            let mut tmp = Vec::new();
            let _ = o.read_to_end(&mut tmp);
            *buf.lock().unwrap() = tmp;
        }));
    }
    if let Some(mut e) = child.stderr.take() {
        let buf = Arc::clone(&err_buf);
        readers.push(std::thread::spawn(move || {
            use std::io::Read;
            let mut tmp = Vec::new();
            let _ = e.read_to_end(&mut tmp);
            *buf.lock().unwrap() = tmp;
        }));
    }

    let started = Instant::now();
    let ok = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.success(),
            Ok(None) => {
                if started.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "解析超时：yt-dlp {}s 内无响应（站点可能被限流或网络不通）",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(e) => return Err(format!("等待 yt-dlp 失败: {e}")),
        }
    };
    for r in readers {
        let _ = r.join();
    }
    let stdout = std::mem::take(&mut *out_buf.lock().unwrap());
    let stderr = std::mem::take(&mut *err_buf.lock().unwrap());
    Ok((ok, stdout, stderr))
}

/// 单个 URL 解析元数据（yt-dlp -J）
pub fn probe_url(bin: &Path, url: &str, s: &Settings, ffmpeg: &str) -> Result<VideoMeta, String> {
    let mut last_err = String::from("解析失败");
    for attempt in 0..2 {
        let mut cmd = Command::new(bin);
        cmd.arg("-J")
            .arg("--no-warnings")
            .arg("--no-playlist")
            .arg("--socket-timeout")
            .arg("30");
        if !ffmpeg.is_empty() {
            cmd.arg("--ffmpeg-location").arg(ffmpeg);
        }
        match s.cookie_mode.as_str() {
            "browser" => {
                cmd.arg("--cookies-from-browser").arg(&s.cookie_browser);
            }
            "file" => {
                if !s.cookie_file.trim().is_empty() {
                    cmd.arg("--cookies").arg(expand_path(&s.cookie_file));
                }
            }
            _ => {}
        }
        cmd.arg(url);
        apply_env(&mut cmd, &s.extra_args);

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let (ok, stdout, stderr) = match run_capture(cmd, Duration::from_secs(70)) {
            Ok(v) => v,
            Err(e) => {
                log_probe(&format!("[timeout/spawn] url={url} {e}"));
                return Err(e);
            }
        };

        if ok {
            match serde_json::from_slice::<serde_json::Value>(&stdout) {
                Ok(v) => {
                    log_probe(&format!("[ok] attempt={} url={url}", attempt + 1));
                    return Ok(build_meta(&v, url));
                }
                Err(e) => {
                    last_err = format!("解析元数据失败: {e}");
                    log_probe(&format!(
                        "[json-error] {last_err}\nstdout-head={}",
                        String::from_utf8_lossy(&stdout)
                            .chars()
                            .take(300)
                            .collect::<String>()
                    ));
                }
            }
        } else {
            let err = String::from_utf8_lossy(&stderr);
            log_probe(&format!(
                "[fail] attempt={} url={url}\nstderr:\n{}",
                attempt + 1,
                err.chars().take(2000).collect::<String>()
            ));
            last_err = err
                .lines()
                .rev()
                .find(|l| l.contains("ERROR"))
                .unwrap_or("解析失败，可能是链接无效、需要登录或网络无法访问")
                .replace("ERROR: ", "")
                .trim()
                .to_string();
        }

        if attempt == 0 {
            std::thread::sleep(Duration::from_millis(900));
        }
    }
    Err(last_err)
}

fn build_meta(v: &serde_json::Value, url: &str) -> VideoMeta {
    let s_field = |k: &str| v.get(k).and_then(|x| x.as_str()).map(|s| s.to_string());
    let upload_date = s_field("upload_date").map(|d| {
        if d.len() == 8 {
            format!("{}-{}-{}", &d[0..4], &d[4..6], &d[6..8])
        } else {
            d
        }
    });
    let thumbnail = s_field("thumbnail").or_else(|| {
        v.get("thumbnails")
            .and_then(|t| t.as_array())
            .and_then(|arr| arr.last())
            .and_then(|t| t.get("url"))
            .and_then(|u| u.as_str())
            .map(|s| s.to_string())
    });
    let height = v.get("height").and_then(|h| h.as_i64());

    VideoMeta {
        url: url.to_string(),
        title: s_field("title").unwrap_or_else(|| url.to_string()),
        author: s_field("uploader")
            .or_else(|| s_field("channel"))
            .or_else(|| s_field("creator")),
        description: s_field("description"),
        upload_date,
        thumbnail,
        duration: v.get("duration").and_then(|d| d.as_f64()),
        view_count: v.get("view_count").and_then(|d| d.as_i64()),
        webpage_url: s_field("webpage_url"),
        extractor: s_field("extractor_key").or_else(|| s_field("extractor")),
        resolution: height.map(|h| format!("{h}p")),
    }
}

fn pick_latest_video(dir: &Path, _id: &str) -> Option<String> {
    let mut best: Option<(std::time::SystemTime, String)> = None;
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "mp4" | "mkv" | "webm" | "mov" | "flv") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(modified) = meta.modified() else { continue };
        if modified.elapsed().unwrap_or(Duration::from_secs(9999)) > Duration::from_secs(600) {
            continue;
        }
        if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
            best = Some((modified, path.to_string_lossy().to_string()));
        }
    }
    best.map(|(_, p)| p)
}

fn probe_resolution(path: &Path) -> Option<String> {
    let ffprobe = ["ffprobe", "ffprobe.exe"]
        .iter()
        .find_map(|b| tools::locate(b, ""))?;
    let out = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=height",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let h: i64 = text.trim().lines().next()?.trim().parse().ok()?;
    Some(format!("{h}p"))
}

fn format_speed(bps: f64) -> String {
    let (v, unit) = if bps >= 1024.0 * 1024.0 * 1024.0 {
        (bps / 1024.0 / 1024.0 / 1024.0, "GiB/s")
    } else if bps >= 1024.0 * 1024.0 {
        (bps / 1024.0 / 1024.0, "MiB/s")
    } else if bps >= 1024.0 {
        (bps / 1024.0, "KiB/s")
    } else {
        (bps, "B/s")
    };
    format!("{v:.2} {unit}")
}

fn format_eta(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}
