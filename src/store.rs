//! 本地持久化：设置、产出记录、Cookie 缓存。密码永不落盘。

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::model::{ExportRecord, Settings};

pub fn app_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("HiPDA-Eink");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn default_output_dir() -> String {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".to_string());
    let docs = Path::new(&home).join("Documents").join("HiPDA-Eink");
    let _ = std::fs::create_dir_all(&docs);
    docs.display().to_string()
}

fn settings_path() -> PathBuf {
    app_dir().join("settings.json")
}

fn records_path() -> PathBuf {
    app_dir().join("records.json")
}

fn cookie_path() -> PathBuf {
    app_dir().join("cookies.txt")
}

pub fn load_settings() -> Settings {
    match std::fs::read_to_string(settings_path()) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => Settings::default(),
    }
}

pub fn save_settings(s: &Settings) -> Result<()> {
    let path = settings_path();
    let text = serde_json::to_string_pretty(s)?;
    std::fs::write(&path, text)?;
    Ok(())
}

pub fn load_records() -> Vec<ExportRecord> {
    match std::fs::read_to_string(records_path()) {
        Ok(text) => {
            let all: Vec<ExportRecord> = serde_json::from_str(&text).unwrap_or_default();
            // 文件已被手工删除/移动的记录自动清理，避免列表里出现打不开的幽灵条目
            let (alive, gone): (Vec<ExportRecord>, Vec<ExportRecord>) = all
                .into_iter()
                .partition(|r| std::path::Path::new(&r.path).exists());
            if !gone.is_empty() {
                let _ = save_records(&alive);
            }
            alive
        }
        Err(_) => vec![],
    }
}

pub fn save_records(records: &[ExportRecord]) -> Result<()> {
    let text = serde_json::to_string_pretty(records)?;
    std::fs::write(records_path(), text)?;
    Ok(())
}

pub fn add_record(record: ExportRecord) -> Result<()> {
    let mut records = load_records();
    records.retain(|r| r.path != record.path);
    records.insert(0, record);
    records.truncate(60);
    save_records(&records)
}

pub fn save_cookie_dump(dump: &str) -> Result<()> {
    std::fs::write(cookie_path(), dump)?;
    Ok(())
}

pub fn load_cookie_dump() -> Option<String> {
    std::fs::read_to_string(cookie_path()).ok()
}

pub fn clear_cookie_dump() {
    let _ = std::fs::remove_file(cookie_path());
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut idx = 0;
    while value >= 1024.0 && idx < UNITS.len() - 1 {
        value /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{} {}", bytes, UNITS[idx])
    } else {
        format!("{:.1} {}", value, UNITS[idx])
    }
}

pub fn now_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn format_duration(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "--".to_string();
    }
    let total = secs.round() as u64;
    if total < 60 {
        format!("{} 秒", total)
    } else if total < 3600 {
        format!("{} 分 {} 秒", total / 60, total % 60)
    } else {
        format!("{} 小时 {} 分", total / 3600, (total % 3600) / 60)
    }
}
