#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    collections::HashMap,
    net::{Ipv4Addr, ToSocketAddrs},
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{Manager, State};
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
#[derive(Clone, Serialize, Deserialize, Default)]
struct Settings {
    target: String,
    interval: u64,
    adapter: String,
    external: bool,
    threshold: f64,
    background: bool,
    retention: u64,
    theme: String,
}
impl Settings {
    fn defaults() -> Self {
        Self {
            target: "1.1.1.1".into(),
            interval: 2,
            external: true,
            threshold: 100.,
            retention: 30,
            theme: "dark".into(),
            ..Default::default()
        }
    }
}
#[derive(Clone, Serialize, Default)]
struct Adapter {
    name: String,
    received: u64,
    sent: u64,
}
#[derive(Clone, Serialize, Default)]
struct Point {
    time: u64,
    down: Option<f64>,
    up: Option<f64>,
    latency: Option<f64>,
    adapter: String,
    received: u64,
    sent: u64,
    status: String,
    adapters: Vec<Adapter>,
}
struct Runtime {
    settings: Settings,
    point: Point,
    paused: bool,
    history: Vec<Point>,
    events: Vec<(u64, String)>,
    session: u64,
    last: HashMap<String, (u64, u64, Instant)>,
    db: Connection,
}
type Shared = Arc<Mutex<Runtime>>;
fn valid_target(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 253
        && s.split('.').all(|p| {
            !p.is_empty()
                && p.len() <= 63
                && !p.starts_with('-')
                && !p.ends_with('-')
                && p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}
#[cfg(windows)]
#[link(name = "iphlpapi")]
extern "system" {
    fn IcmpCreateFile() -> isize;
    fn IcmpCloseHandle(h: isize) -> i32;
    fn IcmpSendEcho(
        h: isize,
        addr: u32,
        data: *const u8,
        size: u16,
        opts: *const u8,
        reply: *mut u8,
        len: u32,
        timeout: u32,
    ) -> u32;
}
fn ping(target: &str) -> Option<f64> {
    #[cfg(windows)]
    {
        let ip = (target, 0).to_socket_addrs().ok()?.find_map(|a| {
            if let std::net::IpAddr::V4(v) = a.ip() {
                Some(v)
            } else {
                None
            }
        })?;
        unsafe {
            let h = IcmpCreateFile();
            if h == -1 {
                return None;
            }
            let mut buf = [0u32; 128];
            let data = [0u8; 8];
            let n = IcmpSendEcho(
                h,
                u32::from_ne_bytes(ip.octets()),
                data.as_ptr(),
                8,
                std::ptr::null(),
                buf.as_mut_ptr() as *mut u8,
                512,
                1200,
            );
            IcmpCloseHandle(h);
            if n > 0 && buf[1] == 0 {
                Some(buf[2] as f64)
            } else {
                None
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        None
    }
}
fn ps(script: &str) -> Result<String, String> {
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    #[cfg(windows)]
    c.creation_flags(0x08000000);
    let o = c.output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err("Windows information is unavailable or access was denied.".into());
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}
fn init_db(path: &std::path::Path) -> Result<Connection, String> {
    let db = Connection::open(path).map_err(|e| e.to_string())?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=3000; CREATE TABLE IF NOT EXISTS migrations(version INTEGER PRIMARY KEY); CREATE TABLE IF NOT EXISTS samples(time INTEGER, adapter TEXT, down REAL, up REAL, latency REAL, received INTEGER, sent INTEGER); CREATE INDEX IF NOT EXISTS samples_time ON samples(time); CREATE TABLE IF NOT EXISTS events(time INTEGER, detail TEXT); CREATE TABLE IF NOT EXISTS settings(id INTEGER PRIMARY KEY, value TEXT); CREATE TABLE IF NOT EXISTS sessions(id INTEGER PRIMARY KEY, started INTEGER, ended INTEGER, name TEXT); INSERT OR IGNORE INTO migrations VALUES(1);").map_err(|e|e.to_string())?;
    Ok(db)
}
fn monitor(shared: Shared) {
    let mut nets = sysinfo::Networks::new_with_refreshed_list();
    let mut ticks = 0u32;
    loop {
        let (s, paused) = {
            let r = shared.lock().unwrap();
            (r.settings.clone(), r.paused)
        };
        if paused {
            shared.lock().unwrap().last.clear();
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        nets.refresh(true);
        let adapters: Vec<Adapter> = nets
            .iter()
            .map(|(n, d)| Adapter {
                name: n.clone(),
                received: d.total_received(),
                sent: d.total_transmitted(),
            })
            .collect();
        let t = Instant::now();
        let latency = if s.external { ping(&s.target) } else { None };
        let mut r = shared.lock().unwrap();
        let chosen = adapters.iter().find(|a| a.name == s.adapter).or_else(|| {
            adapters
                .iter()
                .filter(|a| !a.name.to_lowercase().contains("loopback"))
                .max_by_key(|a| {
                    r.last
                        .get(&a.name)
                        .map(|(x, y, _)| a.received.saturating_sub(*x) + a.sent.saturating_sub(*y))
                        .unwrap_or(0)
                })
        });
        let mut p = Point {
            time: now(),
            latency,
            adapters: adapters.clone(),
            status: if !s.external {
                "Probes disabled".into()
            } else if latency.is_some() {
                "Probe reachable".into()
            } else {
                "Probe unavailable".into()
            },
            ..Default::default()
        };
        if let Some(a) = chosen {
            p.adapter = a.name.clone();
            p.received = a.received;
            p.sent = a.sent;
            if let Some((rx, tx, prev)) = r.last.get(&a.name) {
                let dt = t.duration_since(*prev).as_secs_f64();
                if dt > 0. && a.received >= *rx && a.sent >= *tx && dt < 60. {
                    p.down = Some((a.received - rx) as f64 * 8. / dt / 1e6);
                    p.up = Some((a.sent - tx) as f64 * 8. / dt / 1e6);
                }
            }
        }
        let old = r.point.clone();
        if old.time > 0 && old.adapter != p.adapter {
            let event = format!("Adapter changed from {} to {}", old.adapter, p.adapter);
            r.events.push((p.time, event.clone()));
            let _ =
                r.db.execute("INSERT INTO events VALUES(?1,?2)", params![p.time, event]);
        }
        if let Some(l) = p.latency {
            if l > s.threshold && old.latency.map_or(true, |v| v <= s.threshold) {
                let e = format!("Latency exceeded {:.0} ms at {:.0} ms", s.threshold, l);
                r.events.push((p.time, e.clone()));
                let _ =
                    r.db.execute("INSERT INTO events VALUES(?1,?2)", params![p.time, e]);
            }
        }
        r.last = adapters
            .iter()
            .map(|a| (a.name.clone(), (a.received, a.sent, t)))
            .collect();
        let _ = r.db.execute(
            "INSERT INTO samples VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![p.time, p.adapter, p.down, p.up, p.latency, p.received, p.sent],
        );
        ticks = ticks.wrapping_add(1);
        if ticks % 60 == 0 {
            let cutoff = now().saturating_sub(r.settings.retention.saturating_mul(86_400_000));
            let _ =
                r.db.execute("DELETE FROM samples WHERE time < ?1", [cutoff]);
            let _ = r.db.execute("DELETE FROM events WHERE time < ?1", [cutoff]);
        }
        if r.history.len() >= 300 {
            r.history.remove(0);
        }
        if r.events.len() > 500 {
            r.events.remove(0);
        }
        r.history.push(p.clone());
        r.point = p;
        drop(r);
        std::thread::sleep(Duration::from_secs(s.interval.clamp(2, 30)));
    }
}
#[derive(Serialize)]
struct Snapshot {
    point: Point,
    history: Vec<Point>,
    events: Vec<(u64, String)>,
    settings: Settings,
    paused: bool,
    started: u64,
}
#[tauri::command]
fn snapshot(state: State<'_, Shared>) -> Snapshot {
    let r = state.lock().unwrap();
    Snapshot {
        point: r.point.clone(),
        history: r.history.clone(),
        events: r.events.clone(),
        settings: r.settings.clone(),
        paused: r.paused,
        started: r.session,
    }
}
#[tauri::command]
fn set_paused(paused: bool, state: State<'_, Shared>) {
    let mut r = state.lock().unwrap();
    r.paused = paused;
    r.last.clear();
}
#[tauri::command]
fn save_settings(settings: Settings, state: State<'_, Shared>) -> Result<(), String> {
    if !valid_target(&settings.target)
        || !(2..=30).contains(&settings.interval)
        || !settings.threshold.is_finite()
        || settings.threshold < 1.
        || settings.threshold > 5000.
        || !(1..=365).contains(&settings.retention)
    {
        return Err("Invalid settings".into());
    }
    let mut r = state.lock().unwrap();
    r.db.execute(
        "INSERT OR REPLACE INTO settings VALUES(1,?1)",
        [serde_json::to_string(&settings).map_err(|e| e.to_string())?],
    )
    .map_err(|e| e.to_string())?;
    r.settings = settings;
    Ok(())
}
#[tauri::command]
async fn diagnose() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {let dns=("example.com",443).to_socket_addrs().map(|a|a.count()).unwrap_or(0); let gateway=ps("Get-NetIPConfiguration | Select-Object InterfaceAlias,IPv4Address,IPv4DefaultGateway,DNSServer | Format-List | Out-String")?; Ok(format!("DNS example.com: {} address(es)\n\nWindows adapter configuration\n{}",dns,gateway))}).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn dns_test(target: String) -> Result<String, String> {
    if !valid_target(&target) {
        return Err("Invalid hostname".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let t = Instant::now();
        let a = (target.as_str(), 0)
            .to_socket_addrs()
            .map_err(|e| e.to_string())?;
        let ips: Vec<String> = a.map(|a| a.ip().to_string()).collect();
        Ok(format!(
            "{} ms · {}",
            t.elapsed().as_millis(),
            ips.join(", ")
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn windows_info(kind: String) -> Result<String, String> {
    let script=match kind.as_str() {"wifi"=>"netsh wlan show interfaces | Out-String","survey"=>"netsh wlan show networks mode=bssid | Out-String","apps"=>"Get-NetTCPConnection -State Established -ErrorAction SilentlyContinue | Group-Object OwningProcess | ForEach-Object { $p=Get-Process -Id ([int]$_.Name) -ErrorAction SilentlyContinue; [PSCustomObject]@{Process=$p.ProcessName;PID=$_.Name;Connections=$_.Count} } | Format-Table -AutoSize | Out-String",_=>return Err("Unknown view".into())};
    tauri::async_runtime::spawn_blocking(move || ps(script))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
fn mark(label: String, state: State<'_, Shared>) -> Result<(), String> {
    if label.trim().is_empty() || label.len() > 120 {
        return Err("Enter a label of up to 120 characters".into());
    }
    let mut r = state.lock().unwrap();
    let t = now();
    r.db.execute("INSERT INTO events VALUES(?1,?2)", params![t, label])
        .map_err(|e| e.to_string())?;
    r.events.push((t, label));
    Ok(())
}
#[tauri::command]
fn report(state: State<'_, Shared>) -> Result<String, String> {
    let r = state.lock().unwrap();
    let mut q =
        r.db.prepare("SELECT time,down,up,latency FROM samples ORDER BY time DESC LIMIT 100000")
            .map_err(|e| e.to_string())?;
    let rows=q.query_map([],|x|Ok(serde_json::json!({"time":x.get::<_,u64>(0)?,"down":x.get::<_,Option<f64>>(1)?,"up":x.get::<_,Option<f64>>(2)?,"latency":x.get::<_,Option<f64>>(3)?}))).map_err(|e|e.to_string())?;
    let data: Vec<_> = rows.filter_map(Result::ok).collect();
    serde_json::to_string_pretty(&data).map_err(|e| e.to_string())
}
fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = init_db(&dir.join("netsense.db")).map_err(std::io::Error::other)?;
            let settings = db
                .query_row("SELECT value FROM settings WHERE id=1", [], |r| {
                    r.get::<_, String>(0)
                })
                .ok()
                .and_then(|v| serde_json::from_str(&v).ok())
                .unwrap_or_else(Settings::defaults);
            let shared = Arc::new(Mutex::new(Runtime {
                settings,
                point: Point::default(),
                paused: false,
                history: vec![],
                events: vec![],
                session: now(),
                last: HashMap::new(),
                db,
            }));
            app.manage(shared.clone());
            let show =
                tauri::menu::MenuItem::with_id(app, "show", "Open NetSense", true, None::<&str>)?;
            let pause = tauri::menu::MenuItem::with_id(
                app,
                "pause",
                "Pause / resume monitoring",
                true,
                None::<&str>,
            )?;
            let quit =
                tauri::menu::MenuItem::with_id(app, "quit", "Exit NetSense", true, None::<&str>)?;
            let menu = tauri::menu::Menu::with_items(app, &[&show, &pause, &quit])?;
            let mut tray = tauri::tray::TrayIconBuilder::new()
                .menu(&menu)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "pause" => {
                        let state = app.state::<Shared>();
                        let mut r = state.lock().unwrap();
                        r.paused = !r.paused;
                        r.last.clear();
                    }
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            std::thread::spawn(move || monitor(shared));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<Shared>();
                let background = state.lock().unwrap().settings.background;
                if background {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            set_paused,
            save_settings,
            diagnose,
            dns_test,
            windows_info,
            mark,
            report
        ])
        .run(tauri::generate_context!())
        .expect("NetSense failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_targets() {
        assert!(valid_target("example.com"));
        assert!(valid_target("1.1.1.1"));
        for s in [
            "",
            "a..b",
            "-bad",
            "example.com;whoami",
            "https://example.com",
        ] {
            assert!(!valid_target(s));
        }
    }
    #[test]
    fn database_round_trip() {
        let db = init_db(std::path::Path::new(":memory:")).unwrap();
        db.execute("INSERT INTO events VALUES(?1,?2)", params![123, "test"])
            .unwrap();
        let n: i64 = db
            .query_row("SELECT count(*) FROM events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }
}
