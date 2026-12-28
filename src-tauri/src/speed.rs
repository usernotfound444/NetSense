use super::{now, ping, Shared};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tauri::{Emitter, State};

static RUNNING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
const DOWNLOAD_LIMIT: u64 = 10_000_000;
const UPLOAD_BYTES: u64 = 1_000_000;

#[derive(Clone, Serialize, Deserialize)]
pub struct ResultData {
    time: u64,
    download_mbps: f64,
    upload_mbps: f64,
    idle_ms: Vec<f64>,
    download_ms: Vec<f64>,
    upload_ms: Vec<f64>,
    downloaded_bytes: u64,
    uploaded_bytes: u64,
}

fn valid_url(url: &str) -> bool {
    if url.len() > 2048 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let (host, port) = authority
        .split_once(':')
        .map_or((authority, None), |(h, p)| (h, Some(p)));
    super::valid_target(host)
        && port.is_none_or(|p| p.parse::<u16>().is_ok_and(|v| v != 0))
        && !url.contains('#')
        && !url.contains('\\')
}

fn transfer(url: &str, upload: bool, active: &AtomicBool) -> Result<(u64, f64), String> {
    let mut cmd = Command::new(super::system_tool("curl.exe"));
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd.args([
        "-q",
        "--silent",
        "--show-error",
        "--fail",
        "--proto",
        "=https",
        "--max-redirs",
        "0",
        "--max-time",
        "30",
        "--max-filesize",
        "10000000",
        "--write-out",
        "%{stderr}%{http_code}",
    ]);
    // Isolated QA can trust its loopback fixture without changing Windows trust.
    if url.starts_with("https://127.0.0.1:") && std::env::args_os().any(|a| a == "--data-dir") {
        if let Some(ca) = std::env::var_os("NETSENSE_TEST_CA") {
            if std::path::Path::new(&ca).is_absolute() {
                cmd.arg("--cacert").arg(ca);
            }
        }
    }
    if upload {
        cmd.args([
            "--max-filesize",
            "1000000",
            "--request",
            "POST",
            "--data-binary",
            "@-",
            "--output",
            "NUL",
        ])
        .stdin(Stdio::piped());
    } else {
        cmd.args(["--output", "-"]).stdin(Stdio::null());
    }
    cmd.args(["--url", url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let start = Instant::now();
    let mut child = cmd
        .spawn()
        .map_err(|_| "Windows curl.exe is unavailable.".to_string())?;
    active.store(true, Ordering::SeqCst);
    let count = Arc::new(AtomicU64::new(0));
    let bytes = count.clone();
    let writer = if upload {
        let mut stdin = child.stdin.take().ok_or("Cannot open upload stream")?;
        Some(std::thread::spawn(move || {
            let block = [0u8; 8192];
            let mut left = UPLOAD_BYTES;
            while left > 0 {
                let n = left.min(block.len() as u64) as usize;
                if stdin.write_all(&block[..n]).is_err() {
                    break;
                }
                bytes.fetch_add(n as u64, Ordering::Relaxed);
                left -= n as u64;
            }
        }))
    } else {
        None
    };
    let mut stdout = child.stdout.take().ok_or("Cannot open response stream")?;
    let read_count = count.clone();
    let reader = std::thread::spawn(move || {
        let mut block = [0u8; 32768];
        loop {
            match stdout.read(&mut block) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if !upload {
                        read_count.fetch_add(n as u64, Ordering::Relaxed);
                        if read_count.load(Ordering::Relaxed) > DOWNLOAD_LIMIT {
                            break;
                        }
                    }
                }
            }
        }
    });
    let status = loop {
        if CANCEL.load(Ordering::Relaxed)
            || (!upload && count.load(Ordering::Relaxed) > DOWNLOAD_LIMIT)
        {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            if let Some(w) = writer {
                let _ = w.join();
            }
            return Err(if CANCEL.load(Ordering::Relaxed) {
                "Test cancelled."
            } else {
                "Download exceeds the 10 MB limit."
            }
            .into());
        }
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    let _ = reader.join();
    if let Some(w) = writer {
        let _ = w.join();
    }
    let n = count.load(Ordering::Relaxed);
    let mut response = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut response);
    }
    let http_ok = response.trim().chars().rev().nth(2) == Some('2');
    if !status.success()
        || !http_ok
        || n == 0
        || n > DOWNLOAD_LIMIT
        || (upload && n != UPLOAD_BYTES)
    {
        return Err(
            "The test server rejected the request, exceeded the limit, or timed out.".into(),
        );
    }
    Ok((
        n,
        n as f64 * 8.0 / start.elapsed().as_secs_f64() / 1_000_000.0,
    ))
}

type LoadedResult = ((u64, f64), Vec<f64>);
fn loaded(url: &str, upload: bool, target: Option<String>) -> Result<LoadedResult, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let active = Arc::new(AtomicBool::new(false));
    let measuring = active.clone();
    let signal = stop.clone();
    let probe = std::thread::spawn(move || {
        let mut samples = Vec::new();
        while !signal.load(Ordering::Relaxed) && !CANCEL.load(Ordering::Relaxed) {
            if measuring.load(Ordering::SeqCst) {
                if let Some(v) = target.as_ref().and_then(|t| ping(t)) {
                    if !signal.load(Ordering::Relaxed) {
                        samples.push(v);
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        samples
    });
    let result = transfer(url, upload, &active);
    stop.store(true, Ordering::Relaxed);
    let samples = probe.join().unwrap_or_default();
    result.map(|r| (r, samples))
}

#[tauri::command]
pub async fn run_speed_test(
    app: tauri::AppHandle,
    download_url: String,
    upload_url: String,
    state: State<'_, Shared>,
) -> Result<ResultData, String> {
    if state.lock().unwrap().settings.metered_mode {
        return Err(
            "Bandwidth tests are disabled while metered mode is enabled in Settings.".into(),
        );
    }
    if !valid_url(&download_url) || !valid_url(&upload_url) {
        return Err("Use HTTPS URLs with a hostname and no credentials or fragments.".into());
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("A test is already running.".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let settings = state.lock().unwrap().settings.clone();
    let finished = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let target = if settings.external {
            Some(settings.target)
        } else {
            None
        };
        let mut idle = Vec::new();
        let _ = app.emit("speed-phase", "Measuring idle latency");
        if let Some(t) = &target {
            for _ in 0..3 {
                if CANCEL.load(Ordering::Relaxed) {
                    return Err("Test cancelled.".into());
                }
                if let Some(v) = ping(t) {
                    idle.push(v);
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        let _ = app.emit("speed-phase", "Testing download");
        let ((down_bytes, down), down_ms) = loaded(&download_url, false, target.clone())?;
        let _ = app.emit("speed-phase", "Testing upload");
        let ((up_bytes, up), up_ms) = loaded(&upload_url, true, target)?;
        Ok(ResultData {
            time: now(),
            download_mbps: down,
            upload_mbps: up,
            idle_ms: idle,
            download_ms: down_ms,
            upload_ms: up_ms,
            downloaded_bytes: down_bytes,
            uploaded_bytes: up_bytes,
        })
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    let result = result.and_then(|result| {
        let r = state.lock().unwrap();
        r.db.execute(
            "INSERT INTO speed_results(time, value) VALUES(?1,?2)",
            rusqlite::params![
                result.time,
                serde_json::to_string(&result).map_err(|e| e.to_string())?
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(result)
    });
    RUNNING.store(false, Ordering::SeqCst);
    let _ = finished.emit("speed-finished", ());
    result
}

#[tauri::command]
pub fn cancel_speed_test() {
    CANCEL.store(true, Ordering::SeqCst);
}
#[tauri::command]
pub fn speed_running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

#[tauri::command]
pub fn speed_history(state: State<'_, Shared>) -> Result<Vec<ResultData>, String> {
    let r = state.lock().unwrap();
    let mut q =
        r.db.prepare("SELECT value FROM speed_results ORDER BY time DESC LIMIT 100")
            .map_err(|e| e.to_string())?;
    let rows = q
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.map(|v| serde_json::from_str(&v.map_err(|e| e.to_string())?).map_err(|e| e.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn urls_are_restricted() {
        assert!(valid_url("https://example.com/test"));
        for v in [
            "http://example.com",
            "https://user@host/",
            "https://host/#frag",
            "file:///tmp",
            "https://host:0/",
        ] {
            assert!(!valid_url(v));
        }
    }
}
