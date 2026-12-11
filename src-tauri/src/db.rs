use crate::models::{DownloadRecord, Settings};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;

CREATE TABLE IF NOT EXISTS downloads (
  id            TEXT PRIMARY KEY,
  url           TEXT NOT NULL,
  title         TEXT,
  author        TEXT,
  description   TEXT,
  upload_date   TEXT,
  thumbnail     TEXT,
  duration      REAL,
  webpage_url   TEXT,
  extractor     TEXT,
  view_count    INTEGER,
  resolution    TEXT,
  file_path     TEXT,
  file_size     INTEGER,
  status        TEXT NOT NULL DEFAULT 'pending',
  progress      REAL NOT NULL DEFAULT 0,
  speed         TEXT,
  eta           TEXT,
  error         TEXT,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_downloads_created ON downloads(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_downloads_status  ON downloads(status);

CREATE TABLE IF NOT EXISTS settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
"#;

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(SCHEMA)?;
    Ok(conn)
}

fn row_to_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadRecord> {
    Ok(DownloadRecord {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        author: row.get(3)?,
        description: row.get(4)?,
        upload_date: row.get(5)?,
        thumbnail: row.get(6)?,
        duration: row.get(7)?,
        webpage_url: row.get(8)?,
        extractor: row.get(9)?,
        view_count: row.get(10)?,
        resolution: row.get(11)?,
        file_path: row.get(12)?,
        file_size: row.get(13)?,
        status: row.get(14)?,
        progress: row.get(15)?,
        speed: row.get(16)?,
        eta: row.get(17)?,
        error: row.get(18)?,
        created_at: row.get(19)?,
        updated_at: row.get(20)?,
    })
}

const COLS: &str = "id,url,title,author,description,upload_date,thumbnail,duration,webpage_url,
  extractor,view_count,resolution,file_path,file_size,status,progress,speed,eta,error,created_at,updated_at";

pub fn insert(conn: &Connection, r: &DownloadRecord) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO downloads (id,url,title,author,description,upload_date,thumbnail,duration,
          webpage_url,extractor,view_count,resolution,file_path,file_size,status,progress,speed,eta,error,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)",
        params![
            r.id, r.url, r.title, r.author, r.description, r.upload_date, r.thumbnail, r.duration,
            r.webpage_url, r.extractor, r.view_count, r.resolution, r.file_path, r.file_size,
            r.status, r.progress, r.speed, r.eta, r.error, r.created_at, r.updated_at
        ],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, id: &str) -> rusqlite::Result<Option<DownloadRecord>> {
    let sql = format!("SELECT {COLS} FROM downloads WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_record).optional()
}

pub fn list(conn: &Connection) -> rusqlite::Result<Vec<DownloadRecord>> {
    let sql = format!("SELECT {COLS} FROM downloads ORDER BY created_at DESC LIMIT 500");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], row_to_record)?;
    rows.collect()
}

pub fn update_progress(
    conn: &Connection,
    id: &str,
    status: &str,
    progress: f64,
    speed: Option<&str>,
    eta: Option<&str>,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE downloads SET status=?2, progress=?3, speed=?4, eta=?5, updated_at=?6 WHERE id=?1",
        params![id, status, progress, speed, eta, now()],
    )?;
    Ok(())
}

pub fn finish(
    conn: &Connection,
    id: &str,
    file_path: Option<&str>,
    file_size: Option<i64>,
    resolution: Option<&str>,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE downloads SET status='done', progress=100, speed=NULL, eta=NULL, error=NULL,
           file_path=?2, file_size=?3, resolution=COALESCE(?4, resolution), updated_at=?5 WHERE id=?1",
        params![id, file_path, file_size, resolution, now()],
    )?;
    Ok(())
}

pub fn fail(conn: &Connection, id: &str, error: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE downloads SET status='failed', speed=NULL, eta=NULL, error=?2, updated_at=?3 WHERE id=?1",
        params![id, error, now()],
    )?;
    Ok(())
}

pub fn set_status(conn: &Connection, id: &str, status: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE downloads SET status=?2, updated_at=?3 WHERE id=?1",
        params![id, status, now()],
    )?;
    Ok(())
}

pub fn delete(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM downloads WHERE id=?1", params![id])?;
    Ok(())
}

pub fn clear_by_status(conn: &Connection, statuses: &[&str]) -> rusqlite::Result<()> {
    let marks = statuses.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let sql = format!("DELETE FROM downloads WHERE status IN ({marks})");
    conn.execute(&sql, rusqlite::params_from_iter(statuses.iter()))?;
    Ok(())
}

pub fn load_settings(conn: &Connection) -> Settings {
    let mut s = Settings::default();
    let Ok(mut stmt) = conn.prepare("SELECT key, value FROM settings") else {
        return s;
    };
    let Ok(rows) = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    }) else {
        return s;
    };
    for row in rows.flatten() {
        let (k, v) = row;
        match k.as_str() {
            "download_dir" => s.download_dir = v,
            "ytdlp_path" => s.ytdlp_path = v,
            "ffmpeg_path" => s.ffmpeg_path = v,
            "prefer" => s.prefer = v,
            "concurrency" => s.concurrency = v.parse().unwrap_or(2).clamp(1, 8),
            "cookie_mode" => s.cookie_mode = v,
            "cookie_browser" => s.cookie_browser = v,
            "cookie_file" => s.cookie_file = v,
            "language" => s.language = v,
            "extra_args" => s.extra_args = v,
            "write_info_json" => s.write_info_json = v == "1" || v == "true",
            _ => {}
        }
    }
    s
}

pub fn save_settings(conn: &Connection, s: &Settings) -> rusqlite::Result<()> {
    let pairs: Vec<(&str, String)> = vec![
        ("download_dir", s.download_dir.clone()),
        ("ytdlp_path", s.ytdlp_path.clone()),
        ("ffmpeg_path", s.ffmpeg_path.clone()),
        ("prefer", s.prefer.clone()),
        ("concurrency", s.concurrency.to_string()),
        ("cookie_mode", s.cookie_mode.clone()),
        ("cookie_browser", s.cookie_browser.clone()),
        ("cookie_file", s.cookie_file.clone()),
        ("language", s.language.clone()),
        ("extra_args", s.extra_args.clone()),
        (
            "write_info_json",
            if s.write_info_json { "1" } else { "0" }.to_string(),
        ),
    ];
    let tx = conn.unchecked_transaction()?;
    for (k, v) in pairs {
        tx.execute(
            "INSERT INTO settings(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![k, v],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn stats(conn: &Connection) -> (i64, i64, i64) {
    let total: i64 = conn
        .query_row("SELECT COUNT(*) FROM downloads", [], |r| r.get(0))
        .unwrap_or(0);
    let done: i64 = conn
        .query_row("SELECT COUNT(*) FROM downloads WHERE status='done'", [], |r| {
            r.get(0)
        })
        .unwrap_or(0);
    let bytes: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(file_size),0) FROM downloads WHERE status='done'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    (total, done, bytes)
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
