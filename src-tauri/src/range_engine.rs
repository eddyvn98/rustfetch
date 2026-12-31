use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, COOKIE, RANGE, REFERER, USER_AGENT};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::speed_limiter::SpeedLimiter;

const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36";
const NUM_CHUNKS: usize = 8;

pub struct RangeSession {
    pub task_id: String,
    pub url: String,
    pub save_path: PathBuf,
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub speed_limiter: Arc<SpeedLimiter>,
    pub is_paused: Arc<AtomicBool>,
}

impl RangeSession {
    pub fn new(
        task_id: String,
        url: String,
        save_path: PathBuf,
        referer: Option<String>,
        cookies: Option<String>,
        speed_limiter: Arc<SpeedLimiter>,
        is_paused: Arc<AtomicBool>,
    ) -> Self {
        Self {
            task_id,
            url,
            save_path,
            referer,
            cookies,
            speed_limiter,
            is_paused,
        }
    }

    fn build_headers(&self, range: Option<String>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_UA));
        headers.insert(ACCEPT, HeaderValue::from_static("*/*"));

        if let Some(ref r) = self.referer {
            if let Ok(val) = HeaderValue::from_str(r) {
                headers.insert(REFERER, val);
            }
        }
        if let Some(ref c) = self.cookies {
            if let Ok(val) = HeaderValue::from_str(c) {
                headers.insert(COOKIE, val);
            }
        }
        if let Some(rg) = range {
            if let Ok(val) = HeaderValue::from_str(&rg) {
                headers.insert(RANGE, val);
            }
        }
        headers
    }

    pub async fn run<F>(&self, on_progress: F) -> Result<String, String>
    where
        F: Fn(u64, u64, u64) + Send + Sync + 'static,
    {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;

        let probe_headers = self.build_headers(Some("bytes=0-0".to_string()));
        let resp = client.get(&self.url).headers(probe_headers).send().await;

        let mut total_bytes = 0u64;
        let mut supports_range = false;

        if let Ok(res) = resp {
            if let Some(cr) = res.headers().get("Content-Range").and_then(|v| v.to_str().ok()) {
                if let Some(total_str) = cr.split('/').last() {
                    if let Ok(val) = total_str.parse::<u64>() {
                        total_bytes = val;
                        supports_range = true;
                    }
                }
            }
            if total_bytes == 0 {
                if let Some(cl) = res.headers().get("Content-Length").and_then(|v| v.to_str().ok()) {
                    total_bytes = cl.parse::<u64>().unwrap_or(0);
                }
            }
            if let Some(ar) = res.headers().get("Accept-Ranges").and_then(|v| v.to_str().ok()) {
                if ar.to_lowercase().contains("bytes") {
                    supports_range = true;
                }
            }
        }

        let parent_dir = self.save_path.parent().unwrap_or_else(|| Path::new("."));
        let temp_dir = parent_dir.join(format!("_dwnldata_{}", self.task_id));
        let _ = tokio::fs::create_dir_all(&temp_dir).await;

        let num_workers = if supports_range && total_bytes > 0 { NUM_CHUNKS } else { 1 };
        let chunk_size = if num_workers > 1 { total_bytes / (num_workers as u64) } else { total_bytes };

        let total_downloaded = Arc::new(AtomicU64::new(0));
        let mut join_handles = Vec::new();

        for i in 0..num_workers {
            let start = (i as u64) * chunk_size;
            let end = if i == num_workers - 1 { total_bytes.saturating_sub(1) } else { start + chunk_size - 1 };
            let chunk_file = temp_dir.join(format!("chunk_{:03}.part", i));

            let already = if chunk_file.exists() {
                tokio::fs::metadata(&chunk_file).await.map(|m| m.len()).unwrap_or(0)
            } else {
                0
            };
            total_downloaded.fetch_add(already, Ordering::Relaxed);

            let range_hdr = if supports_range && total_bytes > 0 {
                let current_start = start + already;
                if current_start <= end {
                    Some(format!("bytes={}-{}", current_start, end))
                } else {
                    continue;
                }
            } else {
                None
            };

            let headers = self.build_headers(range_hdr);
            let client_clone = client.clone();
            let url_clone = self.url.clone();
            let is_paused_clone = self.is_paused.clone();
            let limiter_clone = self.speed_limiter.clone();
            let total_dl_clone = total_downloaded.clone();

            join_handles.push(tokio::spawn(async move {
                let req = client_clone.get(&url_clone).headers(headers);
                let res = match req.send().await {
                    Ok(r) => r,
                    Err(_) => return false,
                };

                let mut file = match tokio::fs::OpenOptions::new().create(true).append(true).open(&chunk_file).await {
                    Ok(f) => f,
                    Err(_) => return false,
                };

                let mut stream = res.bytes_stream();
                while let Some(item) = stream.next().await {
                    if is_paused_clone.load(Ordering::Relaxed) {
                        return false;
                    }
                    if let Ok(bytes) = item {
                        limiter_clone.consume(bytes.len()).await;
                        if file.write_all(&bytes).await.is_err() {
                            return false;
                        }
                        total_dl_clone.fetch_add(bytes.len() as u64, Ordering::Relaxed);
                    }
                }
                true
            }));
        }

        let mut last_check = Instant::now();
        let mut last_bytes = total_downloaded.load(Ordering::Relaxed);

        while !join_handles.is_empty() {
            if self.is_paused.load(Ordering::Relaxed) {
                return Ok("paused".to_string());
            }

            let now = Instant::now();
            let elapsed = now.duration_since(last_check).as_secs_f64();
            if elapsed >= 0.3 {
                let curr_bytes = total_downloaded.load(Ordering::Relaxed);
                let speed = if elapsed > 0.0 { ((curr_bytes.saturating_sub(last_bytes)) as f64 / elapsed) as u64 } else { 0 };
                on_progress(curr_bytes, total_bytes, speed);
                last_bytes = curr_bytes;
                last_check = now;
            }

            join_handles.retain(|h| !h.is_finished());
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }

        if self.is_paused.load(Ordering::Relaxed) {
            return Ok("paused".to_string());
        }

        let mut out_file = tokio::fs::File::create(&self.save_path).await.map_err(|e| e.to_string())?;
        for i in 0..num_workers {
            let chunk_file = temp_dir.join(format!("chunk_{:03}.part", i));
            if chunk_file.exists() {
                let mut pf = tokio::fs::File::open(&chunk_file).await.map_err(|e| e.to_string())?;
                let mut buf = vec![0u8; 1024 * 1024];
                loop {
                    let n = pf.read(&mut buf).await.map_err(|e| e.to_string())?;
                    if n == 0 { break; }
                    out_file.write_all(&buf[..n]).await.map_err(|e| e.to_string())?;
                }
                let _ = tokio::fs::remove_file(&chunk_file).await;
            }
        }
        let _ = tokio::fs::remove_dir_all(&temp_dir).await;

        on_progress(total_bytes, total_bytes, 0);
        Ok("completed".to_string())
    }
}
