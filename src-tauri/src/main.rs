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
use tauri_plugin_notification::NotificationExt;
mod alerts;
mod checks;
mod diagnostics;
mod dns;
mod files;
mod network;
mod sessions;
mod speed;
mod startup;
mod storage;
mod wifi;
fn default_cooldown() -> u64 {
    300
}
fn default_db_limit() -> u64 {
    256
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn system_tool(relative: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
        .join("System32")
        .join(relative)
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
    #[serde(default)]
    notifications: bool,
    #[serde(default)]
    quiet_during_sessions: bool,
    #[serde(default = "default_cooldown")]
    cooldown_seconds: u64,
    #[serde(default)]
    data_limit_mb: Option<u64>,
    #[serde(default = "default_db_limit")]
    max_db_mb: u64,
    #[serde(default)]
    wifi_monitor: bool,
    #[serde(default)]
    metered_mode: bool,
    #[serde(default)]
    bandwidth_threshold_mbps: Option<f64>,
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
            quiet_during_sessions: true,
            cooldown_seconds: 300,
            max_db_mb: 256,
            ..Default::default()
        }
    }
}
#[derive(Clone, Serialize, Default)]
struct Adapter {
    name: String,
    index: u32,
    kind: String,
    up: bool,
    link_mbps: Option<f64>,
    addresses: Vec<String>,
    dns: Vec<String>,
    gateways: Vec<String>,
    default_route: bool,
    received: u64,
    sent: u64,
}
#[derive(Clone, Serialize, Default)]
struct Point {
    time: u64,
    down: Option<f64>,
    up: Option<f64>,
    latency: Option<f64>,
    target: String,
    gateway_latency: Option<f64>,
    probe_attempted: bool,
    wifi_signal: Option<u32>,
    rx_delta: Option<u64>,
    tx_delta: Option<u64>,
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
    session_rx: u64,
    session_tx: u64,
    pending: Vec<Point>,
    storage_error: Option<String>,
    active_session: Option<i64>,
    session_baseline: u64,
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
    probe(target).0
}
fn probe(target: &str) -> (Option<f64>, bool) {
    #[cfg(windows)]
    {
        let Some(ip) = (target, 0).to_socket_addrs().ok().and_then(|mut a| {
            a.find_map(|a| {
                if let std::net::IpAddr::V4(v) = a.ip() {
                    Some(v)
                } else {
                    None
                }
            })
        }) else {
            return (None, false);
        };
        unsafe {
            let h = IcmpCreateFile();
            if h == -1 {
                return (None, false);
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
            let error = std::io::Error::last_os_error().raw_os_error();
            IcmpCloseHandle(h);
            if n > 0 && buf[1] == 0 {
                (Some(buf[2] as f64), true)
            } else {
                (None, n > 0 || error == Some(11010))
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        (None, false)
    }
}
fn ps(script: &str) -> Result<String, String> {
    let mut c = Command::new(system_tool("WindowsPowerShell\\v1.0\\powershell.exe"));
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
    let mut db = Connection::open(path).map_err(|e| e.to_string())?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=3000; CREATE TABLE IF NOT EXISTS migrations(version INTEGER PRIMARY KEY); CREATE TABLE IF NOT EXISTS samples(time INTEGER, adapter TEXT, down REAL, up REAL, latency REAL, received INTEGER, sent INTEGER); CREATE INDEX IF NOT EXISTS samples_time ON samples(time); CREATE TABLE IF NOT EXISTS events(time INTEGER, detail TEXT); CREATE TABLE IF NOT EXISTS settings(id INTEGER PRIMARY KEY, value TEXT); CREATE TABLE IF NOT EXISTS sessions(id INTEGER PRIMARY KEY, started INTEGER, ended INTEGER, name TEXT); INSERT OR IGNORE INTO migrations VALUES(1);").map_err(|e|e.to_string())?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS speed_results(time INTEGER NOT NULL, value TEXT NOT NULL); CREATE INDEX IF NOT EXISTS speed_results_time ON speed_results(time); INSERT OR IGNORE INTO migrations VALUES(2);").map_err(|e| e.to_string())?;
    storage::migrate(&mut db)?;
    Ok(db)
}
fn flush(r: &mut Runtime) {
    if r.pending.is_empty() {
        return;
    }
    match storage::write_samples(&mut r.db, &r.pending) {
        Ok(()) => {
            r.pending.clear();
            r.storage_error = None;
        }
        Err(e) => {
            r.storage_error = Some(e);
            if r.pending.len() > 1200 {
                r.pending.remove(0);
            }
        }
    }
}
fn monitor(shared: Shared, app: tauri::AppHandle) {
    let mut ticks = 0u32;
    let mut alerts = alerts::Alerts::default();
    let mut wifi_cache = Vec::<wifi::WifiInfo>::new();
    let mut wifi_checked: Option<Instant> = None;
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
        let (adapters, adapter_error) = match network::adapters() {
            Ok(a) => (a, false),
            Err(_) => (Vec::new(), true),
        };
        let t = Instant::now();
        if s.wifi_monitor {
            if wifi_checked.is_none_or(|v| v.elapsed() >= Duration::from_secs(10)) {
                wifi_cache = wifi::read().unwrap_or_default();
                wifi_checked = Some(Instant::now());
            }
        } else {
            wifi_cache.clear();
            wifi_checked = None;
        }
        let gateway = adapters
            .iter()
            .find(|a| {
                a.up && if s.adapter.is_empty() {
                    a.default_route
                } else {
                    a.name == s.adapter
                }
            })
            .and_then(|a| a.gateways.iter().find(|g| g.parse::<Ipv4Addr>().is_ok()))
            .cloned();
        let ((latency, probe_attempted), gateway_latency) = if s.external {
            std::thread::scope(|scope| {
                let g = scope.spawn(|| gateway.as_deref().and_then(ping));
                (probe(&s.target), g.join().unwrap_or(None))
            })
        } else {
            ((None, false), None)
        };
        let mut r = shared.lock().unwrap();
        let chosen = if s.adapter.is_empty() {
            adapters.iter().find(|a| a.default_route && a.up)
        } else {
            adapters.iter().find(|a| a.name == s.adapter && a.up)
        };
        let mut p = Point {
            time: now(),
            latency,
            target: s.target.clone(),
            gateway_latency,
            probe_attempted,
            wifi_signal: chosen.and_then(|a| {
                wifi_cache
                    .iter()
                    .find(|w| w.index == a.index)
                    .map(|w| w.signal)
            }),
            adapters: adapters.clone(),
            status: if adapter_error {
                "Windows interface information unavailable".into()
            } else if chosen.is_none() {
                "No selected route".into()
            } else if !s.external {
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
            if let Some((rx, tx, down, up)) =
                diagnostics::rates(r.last.get(&a.name).copied(), a.received, a.sent, t)
            {
                p.rx_delta = Some(rx);
                p.tx_delta = Some(tx);
                p.down = Some(down);
                p.up = Some(up);
            }
        }
        r.session_rx = r.session_rx.saturating_add(p.rx_delta.unwrap_or(0));
        r.session_tx = r.session_tx.saturating_add(p.tx_delta.unwrap_or(0));
        let bytes = r.session_rx.saturating_add(r.session_tx);
        let quiet = s.quiet_during_sessions && r.active_session.is_some();
        let alert_bytes = if r.active_session.is_some() {
            bytes.saturating_sub(r.session_baseline)
        } else {
            bytes
        };
        let messages = alerts.evaluate(&p, &s, alert_bytes, false, t);
        for message in &messages {
            r.events.push((p.time, message.clone()));
            let _ =
                r.db.execute("INSERT INTO events VALUES(?1,?2)", params![p.time, message]);
        }
        let old = r.point.clone();
        if old.time > 0 && old.adapter != p.adapter {
            let event = if p.adapter.is_empty() {
                "Selected connection lost".into()
            } else if old.adapter.is_empty() {
                "Selected connection recovered".into()
            } else {
                format!("Adapter changed from {} to {}", old.adapter, p.adapter)
            };
            r.events.push((p.time, event.clone()));
            let _ =
                r.db.execute("INSERT INTO events VALUES(?1,?2)", params![p.time, event]);
        }
        if let Some(l) = p.latency {
            if l > s.threshold && old.latency.is_none_or(|v| v <= s.threshold) {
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
        r.pending.push(p.clone());
        if r.pending.len() >= 15 {
            flush(&mut r);
        }
        ticks = ticks.wrapping_add(1);
        if ticks.is_multiple_of(60) {
            flush(&mut r);
            let days = r.settings.retention;
            let limit = r.settings.max_db_mb;
            if let Err(e) = storage::maintain(&mut r.db, days, limit) {
                r.storage_error = Some(e);
            }
        }
        if r.history.len() >= 300 {
            r.history.remove(0);
        }
        if r.events.len() > 500 {
            r.events.remove(0);
        }
        let mut historical = p.clone();
        historical.adapters.clear();
        r.history.push(historical);
        r.point = p;
        drop(r);
        if s.notifications && !quiet {
            for message in messages {
                let _ = app
                    .notification()
                    .builder()
                    .title("NetSense network alert")
                    .body(message)
                    .show();
            }
        }
        std::thread::sleep(
            Duration::from_secs(s.interval.clamp(2, 30)).saturating_sub(t.elapsed()),
        );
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
    session_rx: u64,
    session_tx: u64,
    stats: diagnostics::Statistics,
    findings: Vec<diagnostics::Finding>,
    storage_error: Option<String>,
    active_session: Option<i64>,
    active_session_started: Option<u64>,
}
#[tauri::command]
fn snapshot(state: State<'_, Shared>) -> Snapshot {
    let r = state.lock().unwrap();
    let active_session_started = r.active_session.and_then(|id| {
        r.db.query_row("SELECT started FROM sessions WHERE id=?1", [id], |row| {
            row.get(0)
        })
        .ok()
    });
    Snapshot {
        point: r.point.clone(),
        history: r.history.clone(),
        events: r.events.clone(),
        settings: r.settings.clone(),
        paused: r.paused,
        started: r.session,
        session_rx: r.session_rx,
        session_tx: r.session_tx,
        stats: diagnostics::statistics(&r.history, &r.settings.target),
        findings: diagnostics::findings(&r.history, &r.settings, &r.events),
        storage_error: r.storage_error.clone(),
        active_session: r.active_session,
        active_session_started,
    }
}
#[tauri::command]
fn set_paused(paused: bool, state: State<'_, Shared>) {
    let mut r = state.lock().unwrap();
    r.paused = paused;
    r.last.clear();
    if paused {
        flush(&mut r);
    }
}
#[tauri::command]
fn save_settings(settings: Settings, state: State<'_, Shared>) -> Result<(), String> {
    validate_settings(&settings)?;
    let mut r = state.lock().unwrap();
    if r.active_session.is_some()
        && (settings.target != r.settings.target || settings.adapter != r.settings.adapter)
    {
        return Err("End the active session before changing its target or adapter.".into());
    }
    r.db.execute(
        "INSERT OR REPLACE INTO settings VALUES(1,?1)",
        [serde_json::to_string(&settings).map_err(|e| e.to_string())?],
    )
    .map_err(|e| e.to_string())?;
    r.settings = settings;
    Ok(())
}
#[tauri::command]
fn restore_defaults(state: State<'_, Shared>) -> Result<Settings, String> {
    let settings = Settings::defaults();
    save_settings(settings.clone(), state)?;
    Ok(settings)
}
fn validate_settings(settings: &Settings) -> Result<(), String> {
    if !valid_target(&settings.target)
        || !(2..=30).contains(&settings.interval)
        || !settings.threshold.is_finite()
        || settings.threshold < 1.
        || settings.threshold > 5000.
        || !(1..=365).contains(&settings.retention)
        || !(60..=3600).contains(&settings.cooldown_seconds)
        || settings.data_limit_mb == Some(0)
        || settings
            .bandwidth_threshold_mbps
            .is_some_and(|v| !v.is_finite() || !(1.0..=100000.0).contains(&v))
        || !(32..=4096).contains(&settings.max_db_mb)
    {
        return Err("Invalid settings".into());
    }
    Ok(())
}
#[tauri::command]
async fn diagnose() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {let dns=("example.com",443).to_socket_addrs().map(|a|a.count()).unwrap_or(0); let gateway=ps("Get-NetIPConfiguration | Select-Object InterfaceAlias,IPv4Address,IPv4DefaultGateway,DNSServer | Format-List | Out-String")?; Ok(format!("DNS example.com: {} address(es)\n\nWindows adapter configuration\n{}",dns,gateway))}).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn dns_test(target: String, state: State<'_, Shared>) -> Result<String, String> {
    if !valid_target(&target) {
        return Err("Invalid hostname".into());
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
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
    .map_err(|e| e.to_string())?;
    if result.is_err() {
        let mut r = state.lock().unwrap();
        let t = now();
        let _ =
            r.db.execute("INSERT INTO events VALUES(?1,'DNS resolution failed')", [t]);
        r.events.push((t, "DNS resolution failed".into()));
    }
    result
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
fn test_notification(app: tauri::AppHandle) -> Result<(), String> {
    app.notification()
        .builder()
        .title("NetSense")
        .body("Notification delivery test.")
        .show()
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn open_compact(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(w) = app.get_webview_window("compact") {
            w.show().map_err(|e| e.to_string())?;
            return Ok(());
        }
        tauri::WebviewWindowBuilder::new(
            &app,
            "compact",
            tauri::WebviewUrl::App("index.html#compact".into()),
        )
        .title("NetSense monitor")
        .inner_size(370.0, 240.0)
        .resizable(true)
        .always_on_top(true)
        .build()
        .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn close_compact(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "compact" {
        return Err("This command is only available in the compact window.".into());
    }
    window.close().map_err(|e| e.to_string())
}
#[tauri::command]
fn usage_today(state: State<'_, Shared>) -> Result<(u64, u64), String> {
    let mut r = state.lock().unwrap();
    flush(&mut r);
    let midnight = now() / 86_400_000 * 86_400_000;
    r.db.query_row(
        "SELECT COALESCE(SUM(rx),0),COALESCE(SUM(tx),0) FROM (
      SELECT rx_delta rx,tx_delta tx FROM samples WHERE time>=?1
      UNION ALL SELECT rx,tx FROM rollups WHERE time>=?1)",
        [midnight],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(|e| e.to_string())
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
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            if std::env::args().any(|a| a == "--startup") {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            let args: Vec<_> = std::env::args_os().collect();
            let dir = if let Some(i) = args.iter().position(|a| a == "--data-dir") {
                let p = std::path::PathBuf::from(args.get(i + 1).ok_or("Missing data directory")?);
                if !p.is_absolute() {
                    return Err("The data directory must be an absolute path.".into());
                }
                p
            } else {
                app.path().app_data_dir()?
            };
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
                session_rx: 0,
                session_tx: 0,
                pending: Vec::new(),
                storage_error: None,
                active_session: None,
                session_baseline: 0,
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
                        if r.paused {
                            flush(&mut r);
                        }
                    }
                    "quit" => {
                        {
                            let state = app.state::<Shared>();
                            let mut r = state.lock().unwrap();
                            flush(&mut r);
                        }
                        app.exit(0)
                    }
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            let handle = app.handle().clone();
            std::thread::spawn(move || monitor(shared, handle));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                let state = window.state::<Shared>();
                let background = state.lock().unwrap().settings.background;
                if background {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    let mut r = state.lock().unwrap();
                    flush(&mut r);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            startup::startup_enabled,
            startup::set_startup,
            wifi::wifi_status,
            wifi::wifi_survey,
            checks::run_diagnostics,
            dns::dns_compare,
            open_compact,
            close_compact,
            usage_today,
            files::export_report,
            files::backup_database,
            files::restore_database,
            files::database_size,
            files::delete_history,
            sessions::history_query,
            sessions::event_history,
            sessions::save_profile,
            sessions::profiles,
            sessions::apply_profile,
            sessions::delete_profile,
            sessions::start_session,
            sessions::end_session,
            sessions::session_list,
            test_notification,
            speed::run_speed_test,
            speed::cancel_speed_test,
            speed::speed_running,
            speed::speed_history,
            snapshot,
            set_paused,
            save_settings,
            restore_defaults,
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
