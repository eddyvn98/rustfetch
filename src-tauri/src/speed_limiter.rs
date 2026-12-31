use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use tokio::sync::Mutex;

pub struct SpeedLimiter {
    max_bytes_per_sec: AtomicU64,
    state: Mutex<LimiterState>,
}

struct LimiterState {
    tokens: f64,
    last_check: Instant,
}

impl SpeedLimiter {
    pub fn new(max_bps: u64) -> Self {
        Self {
            max_bytes_per_sec: AtomicU64::new(max_bps),
            state: Mutex::new(LimiterState {
                tokens: max_bps as f64,
                last_check: Instant::now(),
            }),
        }
    }

    pub fn set_limit(&self, max_bps: u64) {
        self.max_bytes_per_sec.store(max_bps, Ordering::Relaxed);
    }

    pub fn get_limit(&self) -> u64 {
        self.max_bytes_per_sec.load(Ordering::Relaxed)
    }

    pub async fn consume(&self, bytes: usize) {
        let max_bps = self.max_bytes_per_sec.load(Ordering::Relaxed);
        if max_bps == 0 {
            return;
        }

        loop {
            let mut state = self.state.lock().await;
            let now = Instant::now();
            let elapsed = now.duration_since(state.last_check).as_secs_f64();
            state.last_check = now;

            state.tokens = (state.tokens + elapsed * max_bps as f64).min(max_bps as f64);
            if state.tokens >= bytes as f64 {
                state.tokens -= bytes as f64;
                return;
            }
            drop(state);
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }
}
