use crate::models::ToolInfo;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// 在 PATH 与常见安装位置里查找可执行文件（GUI 进程 PATH 通常很短，必须补全）
pub fn locate(bin: &str, custom: &str) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    candidates.push(PathBuf::from(bin));

    if let Ok(paths) = std::env::var("PATH") {
        for dir in std::env::split_paths(&paths) {
            candidates.push(dir.join(bin));
        }
    }

    let home = std::env::var("HOME").unwrap_or_default();
    let extra = [
        "/opt/homebrew/bin".to_string(),
        "/usr/local/bin".to_string(),
        "/usr/bin".to_string(),
        "/bin".to_string(),
        "/opt/local/bin".to_string(),
        format!("{home}/.local/bin"),
        format!("{home}/bin"),
        format!("{home}/.cargo/bin"),
        "/snap/bin".to_string(),
        "C:/Windows/System32".to_string(),
        format!("{home}/AppData/Local/Microsoft/WinGet/Links"),
    ];
    for dir in extra {
        candidates.push(PathBuf::from(&dir).join(bin));
        candidates.push(PathBuf::from(&dir).join(format!("{bin}.exe")));
    }

    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    None
}

fn run_version(path: &Path) -> Option<String> {
    let out = Command::new(path).arg("--version").output().ok()?;
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    if text.trim().is_empty() {
        // 部分 ffmpeg 构建把 --version 输出到 stderr
        text = String::from_utf8_lossy(&out.stderr).to_string();
    }
    let first = text.lines().next().unwrap_or("").trim();
    if first.is_empty() {
        return None;
    }
    // "ffmpeg version 7.1 Copyright (c) ..." → "7.1"
    if let Some(rest) = first.strip_prefix("ffmpeg version ") {
        return Some(rest.split_whitespace().next().unwrap_or(rest).to_string());
    }
    Some(first.chars().take(32).collect())
}

pub fn probe_ytdlp(custom: &str) -> ToolInfo {
    match locate("yt-dlp", custom) {
        Some(p) => ToolInfo {
            available: true,
            version: run_version(&p).unwrap_or_else(|| "unknown".into()),
            path: p.to_string_lossy().to_string(),
            source: if custom.trim().is_empty() {
                "auto".into()
            } else {
                "manual".into()
            },
            hint: String::new(),
        },
        None => ToolInfo {
            available: false,
            path: String::new(),
            version: String::new(),
            source: "missing".into(),
            hint: "未找到 yt-dlp，可一键下载或手动指定路径".into(),
        },
    }
}

pub fn probe_ffmpeg(custom: &str) -> ToolInfo {
    match locate("ffmpeg", custom) {
        Some(p) => ToolInfo {
            available: true,
            version: run_version(&p).unwrap_or_else(|| "unknown".into()),
            path: p.to_string_lossy().to_string(),
            source: if custom.trim().is_empty() {
                "auto".into()
            } else {
                "manual".into()
            },
            hint: String::new(),
        },
        None => ToolInfo {
            available: false,
            path: String::new(),
            version: String::new(),
            source: "missing".into(),
            hint: "合并高清音视频轨道需要 ffmpeg".into(),
        },
    }
}

/// 读取系统代理（GUI 进程拿不到 shell 的 http_proxy，必须自己取）
#[cfg(target_os = "macos")]
pub fn system_proxy() -> Option<String> {
    let out = Command::new("scutil").arg("--proxy").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let get = |key: &str| -> Option<String> {
        text.lines()
            .find(|l| l.trim_start().starts_with(&format!("{key} :")))
            .and_then(|l| l.split(':').nth(1))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    for (flag, host, port) in [
        ("HTTPSEnable", "HTTPSProxy", "HTTPSPort"),
        ("HTTPEnable", "HTTPProxy", "HTTPPort"),
    ] {
        if get(flag).as_deref() == Some("1") {
            if let (Some(h), Some(p)) = (get(host), get(port)) {
                return Some(format!("http://{h}:{p}"));
            }
        }
    }
    None
}

#[cfg(not(target_os = "macos"))]
pub fn system_proxy() -> Option<String> {
    std::env::var("HTTPS_PROXY")
        .ok()
        .or_else(|| std::env::var("https_proxy").ok())
        .or_else(|| std::env::var("HTTP_PROXY").ok())
}

pub fn ytdlp_asset_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "yt-dlp.exe"
    }
    #[cfg(target_os = "macos")]
    {
        "yt-dlp_macos"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "yt-dlp_linux_aarch64"
    }
    #[cfg(all(target_os = "linux", not(target_arch = "aarch64")))]
    {
        "yt-dlp_linux"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        "yt-dlp"
    }
}

pub fn binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    }
}

/// 从 GitHub Release 拉取官方二进制，边下载边回报字节进度（含镜像回退与 Win 安全替换）
pub fn download_ytdlp<F: FnMut(u64, u64)>(dest_dir: &Path, mut on_progress: F) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("创建目录失败: {e}"))?;
    let dest = dest_dir.join(binary_name());
    let tmp = dest_dir.join(format!("{}.part", binary_name()));
    let _ = std::fs::remove_file(&tmp);

    let url = format!(
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/{}",
        ytdlp_asset_name()
    );

    let mut last = String::from("网络不可用");
    let mut ok = false;
    for cand in mirrors(&url) {
        match download_url(&cand, &tmp, &mut on_progress) {
            Ok(n) if n > 1024 * 1024 => {
                ok = true;
                break;
            }
            Ok(n) => last = format!("下载内容异常（仅 {n} 字节）"),
            Err(e) => last = e,
        }
        let _ = std::fs::remove_file(&tmp);
    }
    if !ok {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("下载 yt-dlp 失败：{last}"));
    }

    atomic_replace(&tmp, &dest)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
    }

    Ok(dest)
}

pub fn ffmpeg_bin_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

pub fn ffprobe_bin_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "ffprobe.exe"
    } else {
        "ffprobe"
    }
}

/// macOS 没有官方静态包，交给 brew；Windows / Linux 下载 BtbN 静态构建并解出 ffmpeg/ffprobe
/// 注意：内部用 `cfg!()` 而不是 `#[cfg]`，让 Windows 分支在开发机上也能被编译器检查
pub fn install_ffmpeg<F: FnMut(u64, u64)>(dest_dir: &Path, mut on_progress: F) -> Result<PathBuf, String> {
    if cfg!(target_os = "macos") {
        return Err("macOS 请执行 brew install ffmpeg，或在设置里手动指定 ffmpeg 路径".into());
    }

    let asset = if cfg!(target_os = "windows") {
        "ffmpeg-master-latest-win64-gpl.zip"
    } else {
        "ffmpeg-master-latest-linux64-gpl.tar.xz"
    };

    let cache = dest_dir.join(".cache");
    std::fs::create_dir_all(&cache).map_err(|e| format!("创建缓存目录失败: {e}"))?;
    let archive = cache.join(asset);
    let _ = std::fs::remove_file(&archive);

    let url = format!("https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/{asset}");
    let mut last = String::from("网络不可用");
    let mut ok = false;
    for cand in mirrors(&url) {
        match download_url(&cand, &archive, &mut on_progress) {
            Ok(n) if n > 5 * 1024 * 1024 => {
                ok = true;
                break;
            }
            Ok(n) => last = format!("安装包不完整（{n} 字节）"),
            Err(e) => last = e,
        }
        let _ = std::fs::remove_file(&archive);
    }
    if !ok {
        let _ = std::fs::remove_file(&archive);
        return Err(format!("下载 ffmpeg 失败：{last}"));
    }

    // 解压：Windows 10+ 自带 bsdtar，可直接处理 zip
    let out = cache.join("ffmpeg-extract");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).map_err(|e| format!("创建解压目录失败: {e}"))?;

    let res = if cfg!(target_os = "windows") {
        let tar = std::env::var("SystemRoot")
            .map(|r| format!("{r}\\System32\\tar.exe"))
            .unwrap_or_else(|_| "tar".to_string());
        Command::new(tar)
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(&out)
            .output()
    } else {
        Command::new("tar")
            .arg("-xJf")
            .arg(&archive)
            .arg("-C")
            .arg(&out)
            .output()
    };

    let res = res.map_err(|e| format!("调用解压工具失败: {e}"))?;
    if !res.status.success() {
        let msg = String::from_utf8_lossy(&res.stderr);
        return Err(format!(
            "解压失败: {}",
            msg.lines().next().unwrap_or("未知错误").trim()
        ));
    }

    let ff =
        find_file(&out, ffmpeg_bin_name()).ok_or_else(|| "安装包中未找到 ffmpeg".to_string())?;
    let dest = dest_dir.join(ffmpeg_bin_name());
    let tmp = dest_dir.join(format!("{}.part", ffmpeg_bin_name()));
    std::fs::copy(&ff, &tmp).map_err(|e| format!("复制失败: {e}"))?;
    atomic_replace(&tmp, &dest)?;

    if let Some(fp) = find_file(&out, ffprobe_bin_name()) {
        let d2 = dest_dir.join(ffprobe_bin_name());
        let t2 = dest_dir.join(format!("{}.part", ffprobe_bin_name()));
        if std::fs::copy(&fp, &t2).is_ok() {
            if atomic_replace(&t2, &d2).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&d2, std::fs::Permissions::from_mode(0o755));
                }
            }
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
    }

    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_file(&archive);
    Ok(dest)
}

/// 查询 GitHub 上的最新版本号
pub fn latest_ytdlp_version() -> Result<String, String> {
    let url = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
    let mut last = String::from("网络不可用");
    for cand in mirrors(url) {
        match fetch_text(&cand) {
            Ok(t) => {
                let v: serde_json::Value = match serde_json::from_str(&t) {
                    Ok(v) => v,
                    Err(_) => {
                        last = "版本接口返回异常".into();
                        continue;
                    }
                };
                if let Some(tag) = v.get("tag_name").and_then(|x| x.as_str()) {
                    return Ok(tag.trim().to_string());
                }
                last = "版本接口缺少 tag_name".into();
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// 逐段比较 "2026.12.06" 这类版本号
pub fn version_gt(a: &str, b: &str) -> bool {
    fn nums(s: &str) -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty() && p.len() <= 9)
            .filter_map(|p| p.parse::<u64>().ok())
            .collect()
    }
    let (x, y) = (nums(a), nums(b));
    for i in 0..x.len().max(y.len()) {
        let xi = *x.get(i).unwrap_or(&0);
        let yi = *y.get(i).unwrap_or(&0);
        if xi != yi {
            return xi > yi;
        }
    }
    false
}

// ---------- 内部工具 ----------

/// 官方地址 + 国内可达镜像，逐个尝试
fn mirrors(url: &str) -> Vec<String> {
    vec![
        url.to_string(),
        format!("https://ghfast.top/{url}"),
        format!("https://gh-proxy.com/{url}"),
        format!("https://ghproxy.net/{url}"),
    ]
}

fn http_client(use_proxy: bool) -> Result<reqwest::blocking::Client, String> {
    let mut b = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(1800))
        .user_agent("YTGui/1.0");
    if use_proxy {
        if let Some(p) = system_proxy() {
            if let Ok(px) = reqwest::Proxy::all(&p) {
                b = b.proxy(px);
            }
        }
    }
    b.build().map_err(|e| format!("初始化网络客户端失败: {e}"))
}

/// 写盘时按字节回报进度，节流到 ~220ms 一次，避免事件风暴
fn stream_to_file(
    resp: Result<reqwest::blocking::Response, reqwest::Error>,
    tmp: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<u64, String> {
    let mut resp = resp.map_err(|e| format!("连接失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let total = resp.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(tmp).map_err(|e| format!("写入失败: {e}"))?;
    let mut buf = [0u8; 64 * 1024];
    let mut got: u64 = 0;
    let mut last_emit = Instant::now();
    on_progress(0, total);
    loop {
        let n = resp.read(&mut buf).map_err(|e| format!("读取数据流失败: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("写入失败: {e}"))?;
        got += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(220) {
            last_emit = Instant::now();
            on_progress(got, total);
        }
    }
    file.flush().ok();
    on_progress(got, total);
    Ok(got)
}

/// 先走系统代理，失败再直连（用户换了代理软件时也能装上）
fn download_url(url: &str, tmp: &Path, on_progress: &mut dyn FnMut(u64, u64)) -> Result<u64, String> {
    let mut last = String::from("网络不可用");
    for use_proxy in [true, false] {
        let client = match http_client(use_proxy) {
            Ok(c) => c,
            Err(e) => {
                last = e;
                continue;
            }
        };
        match stream_to_file(client.get(url).send(), tmp, on_progress) {
            Ok(n) => return Ok(n),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn fetch_text(url: &str) -> Result<String, String> {
    let mut last = String::from("网络不可用");
    for use_proxy in [true, false] {
        let client = match http_client(use_proxy) {
            Ok(c) => c,
            Err(e) => {
                last = e;
                continue;
            }
        };
        match client
            .get(url)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.text())
        {
            Ok(t) => return Ok(t),
            Err(e) => last = format!("{e}"),
        }
    }
    Err(last)
}

/// Windows 上 rename 不能覆盖已存在文件，先备份再替换；被占用时给出可理解的提示
fn atomic_replace(tmp: &Path, dest: &Path) -> Result<(), String> {
    if !dest.exists() {
        return std::fs::rename(tmp, dest).map_err(|e| format!("写入失败: {e}"));
    }
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "tool".into());
    let bak = dest.with_file_name(format!("{name}.bak"));
    let _ = std::fs::remove_file(&bak);
    std::fs::rename(dest, &bak).map_err(|e| {
        format!("旧文件被占用，无法替换（请先等待下载任务结束再更新）: {e}")
    })?;
    if let Err(e) = std::fs::rename(tmp, dest) {
        let _ = std::fs::rename(&bak, dest);
        return Err(format!("写入新版本失败: {e}"));
    }
    let _ = std::fs::remove_file(&bak);
    Ok(())
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut sub: Vec<PathBuf> = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            sub.push(p);
        } else if let Some(n) = p.file_name() {
            if n.to_string_lossy().eq_ignore_ascii_case(name) {
                return Some(p);
            }
        }
    }
    sub.into_iter().find_map(|d| find_file(&d, name))
}
