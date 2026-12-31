use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskStatus {
    Queued,
    Downloading,
    Paused,
    Completed,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum FileCategory {
    Video,
    Music,
    Compressed,
    Programs,
    Documents,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadTask {
    pub id: String,
    pub url: String,
    pub title: String,
    pub status: TaskStatus,
    pub category: FileCategory,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub speed_bps: u64,
    pub progress: f64,
    pub save_path: String,
    pub quality: String,
    pub format_type: String,
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub error_msg: Option<String>,
    pub status_phase: String,
}

impl DownloadTask {
    pub fn new(url: String, title: Option<String>, quality: String, format_type: String, referer: Option<String>, cookies: Option<String>) -> Self {
        let cat = detect_category(&url);
        let clean_title = title.unwrap_or_else(|| {
            if let Ok(parsed) = url::Url::parse(&url) {
                if let Some(segments) = parsed.path_segments() {
                    if let Some(last) = segments.last() {
                        if !last.is_empty() {
                            return last.to_string();
                        }
                    }
                }
            }
            "download_file".to_string()
        });

        let id = format!("{}", chrono::Utc::now().timestamp_millis());
        let default_save = get_category_path(&cat, &clean_title, &format_type);

        Self {
            id,
            url,
            title: clean_title,
            status: TaskStatus::Queued,
            category: cat,
            total_bytes: 0,
            downloaded_bytes: 0,
            speed_bps: 0,
            progress: 0.0,
            save_path: default_save.to_string_lossy().to_string(),
            quality,
            format_type,
            referer,
            cookies,
            error_msg: None,
            status_phase: "Sẵn sàng".to_string(),
        }
    }
}

pub fn detect_category(url_or_name: &str) -> FileCategory {
    let lower = url_or_name.to_lowercase();
    if lower.contains(".m3u8") || lower.contains("/hls/") {
        return FileCategory::Video;
    }

    let ext = lower.split('?').next().unwrap_or("").rsplit('.').next().unwrap_or("");
    match ext {
        "mp4" | "mkv" | "ts" | "webm" | "avi" | "flv" | "mov" | "wmv" => FileCategory::Video,
        "mp3" | "m4a" | "flac" | "wav" | "aac" | "ogg" | "opus" => FileCategory::Music,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "iso" => FileCategory::Compressed,
        "exe" | "msi" | "bat" | "apk" | "cmd" => FileCategory::Programs,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" => FileCategory::Documents,
        _ => FileCategory::Other,
    }
}

pub fn get_category_path(category: &FileCategory, title: &str, format_type: &str) -> PathBuf {
    let base = directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("Downloads"));

    let subfolder = match category {
        FileCategory::Video => "Video",
        FileCategory::Music => "Music",
        FileCategory::Compressed => "Compressed",
        FileCategory::Programs => "Programs",
        FileCategory::Documents => "Documents",
        FileCategory::Other => "General",
    };

    let target_dir = base.join(subfolder);
    let _ = std::fs::create_dir_all(&target_dir);

    let mut safe_name = title.chars().filter(|c| !r#"\/:*?"<>|"#.contains(*c)).collect::<String>();
    if safe_name.is_empty() {
        safe_name = "download_file".to_string();
    }

    if !safe_name.contains('.') && !format_type.is_empty() {
        safe_name = format!("{}.{}", safe_name, format_type);
    }

    target_dir.join(safe_name)
}
