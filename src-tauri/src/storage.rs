use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use crate::models::DownloadTask;

fn get_storage_path() -> PathBuf {
    if let Some(proj_dirs) = directories::ProjectDirs::from("com", "eddyvn98", "rustfetch") {
        let dir = proj_dirs.data_dir();
        let _ = std::fs::create_dir_all(dir);
        return dir.join("downloads_data.json");
    }
    PathBuf::from("downloads_data.json")
}

pub fn load_tasks() -> Vec<DownloadTask> {
    let path = get_storage_path();
    if !path.exists() {
        return Vec::new();
    }

    let mut file = match File::open(&path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };

    let mut contents = String::new();
    if file.read_to_string(&mut contents).is_err() {
        return Vec::new();
    }

    serde_json::from_str(&contents).unwrap_or_default()
}

pub fn save_tasks(tasks: &[DownloadTask]) {
    let path = get_storage_path();
    if let Ok(json) = serde_json::to_string_pretty(tasks) {
        if let Ok(mut file) = File::create(&path) {
            let _ = file.write_all(json.as_bytes());
        }
    }
}
