use serde::{Deserialize, Serialize};

/// 从 `yt-dlp -J` 解析出的视频元数据
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoMeta {
    pub url: String,
    pub title: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub upload_date: Option<String>,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub view_count: Option<i64>,
    pub webpage_url: Option<String>,
    pub extractor: Option<String>,
    pub resolution: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRecord {
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub upload_date: Option<String>,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub webpage_url: Option<String>,
    pub extractor: Option<String>,
    pub view_count: Option<i64>,
    pub resolution: Option<String>,
    pub file_path: Option<String>,
    pub file_size: Option<i64>,
    pub status: String,
    pub progress: f64,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub download_dir: String,
    pub ytdlp_path: String,
    pub ffmpeg_path: String,
    /// best | 2160 | 1080 | 720
    pub prefer: String,
    pub concurrency: u32,
    /// none | browser | file
    pub cookie_mode: String,
    pub cookie_browser: String,
    pub cookie_file: String,
    /// system | zh | en
    pub language: String,
    pub extra_args: String,
    /// 下载完成后写入 .info.json 元数据
    pub write_info_json: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            download_dir: default_download_dir(),
            ytdlp_path: String::new(),
            ffmpeg_path: String::new(),
            prefer: "best".into(),
            concurrency: 2,
            cookie_mode: "none".into(),
            cookie_browser: "chrome".into(),
            cookie_file: String::new(),
            language: "system".into(),
            extra_args: String::new(),
            write_info_json: false,
        }
    }
}

pub fn default_download_dir() -> String {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    format!("{}/Movies/YTGui", home)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub available: bool,
    pub path: String,
    pub version: String,
    pub source: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsStatus {
    pub ytdlp: ToolInfo,
    pub ffmpeg: ToolInfo,
    pub ready: bool,
}
