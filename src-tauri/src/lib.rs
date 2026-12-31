pub mod models;
pub mod storage;
pub mod speed_limiter;
pub mod range_engine;
pub mod ipc;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

use models::{DownloadTask, TaskStatus};
use range_engine::RangeSession;
use speed_limiter::SpeedLimiter;

pub struct AppState {
    pub tasks: Mutex<Vec<DownloadTask>>,
    pub pause_flags: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub speed_limiter: Arc<SpeedLimiter>,
}

#[tauri::command]
async fn get_tasks(state: State<'_, AppState>) -> Result<Vec<DownloadTask>, String> {
    let tasks = state.tasks.lock().await;
    Ok(tasks.clone())
}

#[tauri::command]
async fn add_task(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    title: Option<String>,
    quality: Option<String>,
    format_type: Option<String>,
    referer: Option<String>,
    cookies: Option<String>,
) -> Result<DownloadTask, String> {
    let task = DownloadTask::new(
        url.clone(),
        title,
        quality.unwrap_or_default(),
        format_type.unwrap_or_default(),
        referer,
        cookies,
    );

    {
        let mut tasks = state.tasks.lock().await;
        tasks.insert(0, task.clone());
        storage::save_tasks(&tasks);
    }

    start_task_internal(app, state, task.id.clone()).await?;
    Ok(task)
}

#[tauri::command]
async fn pause_task(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    let flags = state.pause_flags.lock().await;
    if let Some(flag) = flags.get(&task_id) {
        flag.store(true, Ordering::Relaxed);
    }

    let mut tasks = state.tasks.lock().await;
    if let Some(task) = tasks.iter_mut().find(|t| t.id == task_id) {
        task.status = TaskStatus::Paused;
        task.status_phase = "⏸ Đã tạm dừng".to_string();
        storage::save_tasks(&tasks);
    }
    Ok(())
}

#[tauri::command]
async fn resume_task(app: AppHandle, state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    start_task_internal(app, state, task_id).await
}

#[tauri::command]
async fn delete_task(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    let mut tasks = state.tasks.lock().await;
    tasks.retain(|t| t.id != task_id);
    storage::save_tasks(&tasks);
    Ok(())
}

#[tauri::command]
async fn set_speed_limit(state: State<'_, AppState>, max_bps: u64) -> Result<(), String> {
    state.speed_limiter.set_limit(max_bps);
    Ok(())
}

#[tauri::command]
async fn open_file(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    let tasks = state.tasks.lock().await;
    if let Some(task) = tasks.iter().find(|t| t.id == task_id) {
        let p = std::path::Path::new(&task.save_path);
        if p.exists() {
            let _ = std::process::Command::new("cmd")
                .args(["/c", "start", "", &task.save_path])
                .spawn();
        }
    }
    Ok(())
}

#[tauri::command]
async fn open_folder(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    let tasks = state.tasks.lock().await;
    if let Some(task) = tasks.iter().find(|t| t.id == task_id) {
        let p = std::path::Path::new(&task.save_path);
        if p.exists() {
            let _ = std::process::Command::new("explorer")
                .args(["/select,", &task.save_path])
                .spawn();
        }
    }
    Ok(())
}

async fn start_task_internal(app: AppHandle, state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    let (url, save_path, referer, cookies) = {
        let mut tasks = state.tasks.lock().await;
        let task = tasks.iter_mut().find(|t| t.id == task_id).ok_or("Task not found")?;
        task.status = TaskStatus::Downloading;
        task.status_phase = "⚡ Đang tải 8 luồng...".to_string();
        (task.url.clone(), PathBuf::from(&task.save_path), task.referer.clone(), task.cookies.clone())
    };

    let pause_flag = Arc::new(AtomicBool::new(false));
    {
        let mut flags = state.pause_flags.lock().await;
        flags.insert(task_id.clone(), pause_flag.clone());
    }

    let limiter = state.speed_limiter.clone();
    let session = RangeSession::new(task_id.clone(), url, save_path, referer, cookies, limiter, pause_flag);

    let app_clone = app.clone();
    let tid_clone = task_id.clone();

    tokio::spawn(async move {
        let on_prog = move |dl: u64, total: u64, speed: u64| {
            let pct = if total > 0 { (dl as f64) / (total as f64) } else { 0.0 };
            let _ = app_clone.emit("download-progress", serde_json::json!({
                "id": tid_clone,
                "downloaded_bytes": dl,
                "total_bytes": total,
                "speed_bps": speed,
                "progress": pct
            }));
        };

        let result = session.run(on_prog).await;

        let state_handle = app.state::<AppState>();
        let mut tasks = state_handle.tasks.lock().await;
        if let Some(task) = tasks.iter_mut().find(|t| t.id == task_id) {
            match result {
                Ok(status) if status == "completed" => {
                    task.status = TaskStatus::Completed;
                    task.status_phase = "✅ Hoàn tất".to_string();
                    task.progress = 1.0;
                    task.downloaded_bytes = task.total_bytes;
                    let _ = app.emit("task-completed", serde_json::json!({ "id": task_id }));
                }
                Ok(status) if status == "paused" => {
                    task.status = TaskStatus::Paused;
                    task.status_phase = "⏸ Đã tạm dừng".to_string();
                }
                Err(e) => {
                    task.status = TaskStatus::Error;
                    task.status_phase = "❌ Lỗi tải".to_string();
                    task.error_msg = Some(e);
                }
                _ => {}
            }
            storage::save_tasks(&tasks);
        }
    });

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_tasks = storage::load_tasks();
    let state = AppState {
        tasks: Mutex::new(initial_tasks),
        pause_flags: Mutex::new(HashMap::new()),
        speed_limiter: Arc::new(SpeedLimiter::new(0)),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .setup(|app| {
            ipc::start_ipc_server(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_tasks,
            add_task,
            pause_task,
            resume_task,
            delete_task,
            set_speed_limit,
            open_file,
            open_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
