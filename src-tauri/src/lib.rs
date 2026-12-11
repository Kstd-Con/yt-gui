mod db;
mod downloader;
mod models;
mod tools;

use downloader::{Engine, EVT_PROBE_ITEM, EVT_PROBE_START, EVT_TOOL};
use models::{DownloadRecord, Settings, ToolInfo, ToolsStatus, VideoMeta};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ProbeItem {
    url: String,
    ok: bool,
    meta: Option<VideoMeta>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Stats {
    total: i64,
    done: i64,
    bytes: i64,
}

#[tauri::command]
fn get_settings(engine: State<'_, Arc<Engine>>) -> Settings {
    engine.settings_snapshot()
}

#[tauri::command]
fn save_settings(engine: State<'_, Arc<Engine>>, settings: Settings) -> Result<Settings, String> {
    let concurrency = settings.concurrency.clamp(1, 8);
    let mut next = settings;
    next.concurrency = concurrency;
    {
        let conn = engine.db.lock().unwrap();
        db::save_settings(&conn, &next).map_err(|e| e.to_string())?;
    }
    *engine.settings.lock().unwrap() = next.clone();
    engine.set_limit(concurrency);
    Ok(next)
}

/// 同一时刻只允许一个安装任务，避免两次下载写同一个 .part 互相破坏
static INSTALLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct InstallGuard;

impl Drop for InstallGuard {
    fn drop(&mut self) {
        INSTALLING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    current: String,
    latest: Option<String>,
    has_update: bool,
    error: Option<String>,
}

fn detect_all(engine: &Engine) -> ToolsStatus {
    let s = engine.settings_snapshot();

    let mut ytdlp = tools::probe_ytdlp(&s.ytdlp_path);
    if !ytdlp.available {
        let p = engine.local_bin();
        if p.is_file() {
            ytdlp = tools::probe_ytdlp(&p.to_string_lossy());
        }
    }

    let mut ffmpeg = tools::probe_ffmpeg(&s.ffmpeg_path);
    if !ffmpeg.available {
        let p = engine.local_ffmpeg();
        if p.is_file() {
            ffmpeg = tools::probe_ffmpeg(&p.to_string_lossy());
        }
    }

    ToolsStatus {
        ready: ytdlp.available && ffmpeg.available,
        ytdlp,
        ffmpeg,
    }
}

fn empty_tools() -> ToolsStatus {
    let missing = || ToolInfo {
        available: false,
        path: String::new(),
        version: String::new(),
        source: "missing".into(),
        hint: "探测失败".into(),
    };
    ToolsStatus {
        ready: false,
        ytdlp: missing(),
        ffmpeg: missing(),
    }
}

#[tauri::command]
async fn detect_tools(app: AppHandle) -> ToolsStatus {
    let engine = app.state::<Arc<Engine>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || detect_all(&engine))
        .await
        .unwrap_or_else(|_| empty_tools())
}

/// 查询 GitHub 最新版本，判断是否可更新
#[tauri::command]
async fn check_core(app: AppHandle) -> UpdateInfo {
    let engine = app.state::<Arc<Engine>>().inner().clone();
    let tools_now = tauri::async_runtime::spawn_blocking(move || detect_all(&engine))
        .await
        .unwrap_or_else(|_| empty_tools());

    let current = tools_now.ytdlp.version.clone();
    match tauri::async_runtime::spawn_blocking(tools::latest_ytdlp_version).await {
        Ok(Ok(latest)) => UpdateInfo {
            has_update: !current.is_empty() && tools::version_gt(&latest, &current),
            latest: Some(latest),
            current,
            error: None,
        },
        Ok(Err(e)) => UpdateInfo {
            current,
            latest: None,
            has_update: false,
            error: Some(e),
        },
        Err(e) => UpdateInfo {
            current,
            latest: None,
            has_update: false,
            error: Some(e.to_string()),
        },
    }
}

/// 一键安装/更新：target = ytdlp | ffmpeg | all
#[tauri::command]
async fn install_core(app: AppHandle, target: String) -> Result<ToolsStatus, String> {
    let engine = app.state::<Arc<Engine>>().inner().clone();
    if INSTALLING
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .is_err()
    {
        return Err("正在下载核心组件，请稍候…".into());
    }
    let _guard = InstallGuard;
    if engine.busy() {
        return Err("有下载任务正在进行，请等它完成后再更新核心组件".into());
    }
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("bin");

    let target = target.to_ascii_lowercase();
    let want_yt = target == "all" || target == "ytdlp";
    let want_ff = target == "all" || target == "ffmpeg";
    // ffmpeg 已能用就不重复下 100MB
    let ff_ready = tools::probe_ffmpeg("").available || engine.local_ffmpeg().is_file();

    let emit = app.clone();
    let worker = engine.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let step = |name: &str, got: u64, total: u64, pct: f64| {
            let _ = emit.emit(
                EVT_TOOL,
                serde_json::json!({
                    "step": name, "downloaded": got, "total": total, "percent": pct, "done": false
                }),
            );
        };

        if want_yt {
            step("ytdlp", 0, 0, 0.0);
            tools::download_ytdlp(&dir, |got, total| {
                let pct = if total > 0 {
                    (got as f64 / total as f64 * 100.0).min(100.0)
                } else {
                    0.0
                };
                step("ytdlp", got, total, pct);
            })?;
            let p = worker.local_bin();
            let info = tools::probe_ytdlp(&p.to_string_lossy());
            if !info.available {
                return Err("yt-dlp 已下载但无法运行，请检查杀毒软件/安全设置是否拦截".into());
            }
            let _ = emit.emit(EVT_TOOL, serde_json::json!({ "step": "ytdlp", "done": true }));
        }

        if want_ff && !ff_ready {
            step("ffmpeg", 0, 0, 0.0);
            let p = tools::install_ffmpeg(&dir, |got, total| {
                let pct = if total > 0 {
                    (got as f64 / total as f64 * 100.0).min(100.0)
                } else {
                    0.0
                };
                step("ffmpeg", got, total, pct);
            })?;
            if !tools::probe_ffmpeg(&p.to_string_lossy()).available {
                return Err("ffmpeg 已下载但无法运行，请检查安全设置".into());
            }
            let _ = emit.emit(EVT_TOOL, serde_json::json!({ "step": "ffmpeg", "done": true }));
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(tauri::async_runtime::spawn_blocking(move || detect_all(&engine))
        .await
        .unwrap_or_else(|_| empty_tools()))
}

/// 选择目录：非阻塞，主线程不被原生面板卡住
#[tauri::command]
async fn pick_directory(app: AppHandle) -> Option<String> {
    let (tx, mut rx) = tauri::async_runtime::channel::<Option<String>>(1);
    app.dialog().file().pick_folder(move |p| {
        let _ = tx.try_send(
            p.and_then(|f| f.into_path().ok())
                .map(|p| p.to_string_lossy().to_string()),
        );
    });
    rx.recv().await.flatten()
}

#[tauri::command]
async fn pick_file(app: AppHandle) -> Option<String> {
    let (tx, mut rx) = tauri::async_runtime::channel::<Option<String>>(1);
    app.dialog().file().pick_file(move |p| {
        let _ = tx.try_send(
            p.and_then(|f| f.into_path().ok())
                .map(|p| p.to_string_lossy().to_string()),
        );
    });
    rx.recv().await.flatten()
}

/// 解析链接：异步命令 + 逐条 emit，避免阻塞主线程，也让结果边解析边出现
#[tauri::command]
async fn probe_urls(app: AppHandle, urls: Vec<String>) -> Vec<ProbeItem> {
    let engine = app.state::<Arc<Engine>>().inner().clone();
    let bin = match engine.ytdlp_bin() {
        Ok(b) => b,
        Err(e) => {
            return urls
                .into_iter()
                .map(|u| ProbeItem {
                    url: u,
                    ok: false,
                    meta: None,
                    error: Some(e.clone()),
                })
                .collect();
        }
    };
    let settings = engine.settings_snapshot();
    let ffmpeg = engine.ffmpeg_path();

    tauri::async_runtime::spawn_blocking(move || {
        let total = urls.len();
        for (index, u) in urls.iter().enumerate() {
            let _ = app.emit(
                EVT_PROBE_START,
                serde_json::json!({ "url": u, "index": index, "total": total }),
            );
        }

        let mut results = Vec::new();
        for chunk in urls.chunks(3) {
            let handles: Vec<_> = chunk
                .iter()
                .cloned()
                .map(|u| {
                    let bin = bin.clone();
                    let settings = settings.clone();
                    let ffmpeg = ffmpeg.clone();
                    std::thread::spawn(move || {
                        let meta = downloader::probe_url(&bin, &u, &settings, &ffmpeg);
                        (u, meta)
                    })
                })
                .collect();
            for h in handles {
                if let Ok((u, meta)) = h.join() {
                    let item = match meta {
                        Ok(m) => ProbeItem {
                            url: u,
                            ok: true,
                            meta: Some(m),
                            error: None,
                        },
                        Err(e) => ProbeItem {
                            url: u,
                            ok: false,
                            meta: None,
                            error: Some(e),
                        },
                    };
                    let _ = app.emit(EVT_PROBE_ITEM, &item);
                    results.push(item);
                }
            }
        }
        results
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
fn create_downloads(
    engine: State<'_, Arc<Engine>>,
    items: Vec<VideoMeta>,
) -> Result<Vec<DownloadRecord>, String> {
    let now = db::now();
    let mut out = Vec::new();
    {
        let conn = engine.db.lock().unwrap();
        for (i, meta) in items.iter().enumerate() {
            let rec = DownloadRecord {
                id: uuid::Uuid::new_v4().to_string(),
                url: meta.url.clone(),
                title: Some(meta.title.clone()),
                author: meta.author.clone(),
                description: meta.description.clone(),
                upload_date: meta.upload_date.clone(),
                thumbnail: meta.thumbnail.clone(),
                duration: meta.duration,
                webpage_url: meta.webpage_url.clone(),
                extractor: meta.extractor.clone(),
                view_count: meta.view_count,
                resolution: meta.resolution.clone(),
                file_path: None,
                file_size: None,
                status: "queued".into(),
                progress: 0.0,
                speed: None,
                eta: None,
                error: None,
                created_at: now + i as i64,
                updated_at: now,
            };
            db::insert(&conn, &rec).map_err(|e| e.to_string())?;
            out.push(rec);
        }
    }
    engine.enqueue(out.iter().map(|r| r.id.clone()).collect());
    Ok(out)
}

#[tauri::command]
fn list_downloads(engine: State<'_, Arc<Engine>>) -> Result<Vec<DownloadRecord>, String> {
    let conn = engine.db.lock().unwrap();
    db::list(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_stats(engine: State<'_, Arc<Engine>>) -> Stats {
    let conn = engine.db.lock().unwrap();
    let (total, done, bytes) = db::stats(&conn);
    Stats { total, done, bytes }
}

#[tauri::command]
fn retry_download(engine: State<'_, Arc<Engine>>, id: String) -> Result<(), String> {
    {
        let conn = engine.db.lock().unwrap();
        db::update_progress(&conn, &id, "queued", 0.0, None, None)
            .map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "UPDATE downloads SET error=NULL WHERE id=?1",
            rusqlite::params![id],
        );
    }
    engine.enqueue(vec![id]);
    Ok(())
}

#[tauri::command]
fn cancel_download(engine: State<'_, Arc<Engine>>, id: String) {
    engine.cancel(&id);
}

#[tauri::command]
fn delete_download(
    engine: State<'_, Arc<Engine>>,
    id: String,
    remove_file: bool,
) -> Result<(), String> {
    let path = {
        let conn = engine.db.lock().unwrap();
        if remove_file {
            db::get(&conn, &id).ok().flatten().and_then(|r| r.file_path)
        } else {
            None
        }
    };
    if let Some(p) = path {
        if std::path::Path::new(&p).is_file() {
            let _ = std::fs::remove_file(&p);
        }
    }
    let conn = engine.db.lock().unwrap();
    db::delete(&conn, &id).map_err(|e| e.to_string())
}

#[tauri::command]
fn clear_records(engine: State<'_, Arc<Engine>>, only_finished: bool) -> Result<(), String> {
    let conn = engine.db.lock().unwrap();
    let statuses: Vec<&str> = if only_finished {
        vec!["done", "failed", "canceled"]
    } else {
        vec!["done", "failed", "canceled", "queued"]
    };
    db::clear_by_status(&conn, &statuses).map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal_path(app: AppHandle, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = std::path::PathBuf::from(&path);
    if p.is_dir() {
        app.opener()
            .open_path(path, None::<&str>)
            .map_err(|e| e.to_string())
    } else if p.is_file() {
        app.opener()
            .reveal_item_in_dir(&p)
            .map_err(|e| e.to_string())
    } else {
        Err("路径不存在".into())
    }
}

/// 打开某个失败任务的日志文件（yt-dlp 的 Errno 22 不吐路径，只能靠日志回溯）
#[tauri::command]
fn open_download_log(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    id: String,
) -> Result<(), String> {
    let p = engine.log_path(&id);
    if !p.is_file() {
        return Err("该任务没有生成日志".into());
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(p.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// 命令行自检：直接在应用同款环境下跑一次解析，便于定位「解析失败」
pub fn run_probe_cli(url: &str) {
    let settings = Settings::default();
    let bin = tools::locate("yt-dlp", &settings.ytdlp_path)
        .unwrap_or_else(|| std::path::PathBuf::from("yt-dlp"));
    let ff = tools::locate("ffmpeg", "")
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    println!("yt-dlp = {}", bin.display());
    println!("ffmpeg = {}", ff);
    println!("system proxy = {:?}", tools::system_proxy());
    match downloader::probe_url(&bin, url, &settings, &ff) {
        Ok(m) => println!(
            "RESULT=OK\n{}",
            serde_json::to_string_pretty(&m).unwrap_or_default()
        ),
        Err(e) => println!("RESULT=ERR\n{e}"),
    }
}

/// 命令行诊断：用与应用相同的代码路径安装/更新核心组件
pub fn run_install_cli(target: &str) {
    use std::path::PathBuf;
    let dir = std::env::var("YTGUI_BIN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("ytgui-bin"));
    println!("bin dir = {}", dir.display());
    println!("system proxy = {:?}", tools::system_proxy());
    match tools::latest_ytdlp_version() {
        Ok(v) => println!("latest yt-dlp = {v}"),
        Err(e) => println!("latest yt-dlp = <查询失败: {e}>"),
    }

    let t = target.to_ascii_lowercase();
    if t == "all" || t == "ytdlp" {
        let started = std::time::Instant::now();
        match tools::download_ytdlp(&dir, |got, total| {
            let pct = if total > 0 {
                got as f64 / total as f64 * 100.0
            } else {
                0.0
            };
            print!("\r[yt-dlp] {pct:5.1}%  {got} / {total}   ");
            use std::io::Write;
            let _ = std::io::stdout().flush();
        }) {
            Ok(p) => {
                let info = tools::probe_ytdlp(&p.to_string_lossy());
                println!(
                    "\nyt-dlp OK in {:?}: {} -> {}",
                    started.elapsed(),
                    p.display(),
                    info.version
                );
            }
            Err(e) => println!("\nyt-dlp FAIL: {e}"),
        }
    }

    if t == "all" || t == "ffmpeg" {
        let started = std::time::Instant::now();
        match tools::install_ffmpeg(&dir, |got, total| {
            let pct = if total > 0 {
                got as f64 / total as f64 * 100.0
            } else {
                0.0
            };
            print!("\r[ffmpeg] {pct:5.1}%  {got} / {total}   ");
            use std::io::Write;
            let _ = std::io::stdout().flush();
        }) {
            Ok(p) => {
                let info = tools::probe_ffmpeg(&p.to_string_lossy());
                println!("\nffmpeg OK in {:?}: {} -> {}", started.elapsed(), p.display(), info.version);
            }
            Err(e) => println!("\nffmpeg FAIL: {e}"),
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("无法获取应用目录: {e}"))?;
            std::fs::create_dir_all(&app_dir)?;
            std::fs::create_dir_all(app_dir.join("bin")).ok();

            let conn = db::open(&app_dir.join("ytgui.db"))?;
            let settings = db::load_settings(&conn);
            let engine = Engine::new(conn, settings, app.handle().clone(), app_dir.join("bin"));
            app.manage(engine);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            detect_tools,
            check_core,
            install_core,
            pick_directory,
            pick_file,
            probe_urls,
            create_downloads,
            list_downloads,
            get_stats,
            retry_download,
            cancel_download,
            delete_download,
            clear_records,
            reveal_path,
            open_download_log
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
