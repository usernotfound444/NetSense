use super::{flush, now, ps, Shared};
use rusqlite::{backup::Backup, Connection, OpenFlags, OptionalExtension};
use serde_json::json;
use std::path::Path;
use tauri::State;

fn choose(save: bool, kind: &str) -> Result<Option<String>, String> {
    // Automated Windows QA may use fixed filenames inside its explicit data directory.
    if std::env::var_os("NETSENSE_QA_FILES").is_some() {
        let args: Vec<_> = std::env::args_os().collect();
        let i = args
            .iter()
            .position(|a| a == "--data-dir")
            .ok_or("QA requires an isolated data directory.")?;
        let dir = std::path::PathBuf::from(args.get(i + 1).ok_or("Missing QA data directory.")?);
        if !dir.is_absolute() {
            return Err("QA data directory must be absolute.".into());
        }
        let name = match kind {
            "json" => "qa-report.json",
            "csv" => "qa-report.csv",
            "db" => "qa-backup.db",
            _ => return Err("Unsupported file type.".into()),
        };
        return Ok(Some(dir.join(name).to_string_lossy().into_owned()));
    }
    let class = if save {
        "SaveFileDialog"
    } else {
        "OpenFileDialog"
    };
    let filter = match kind {
        "json" => "JSON report (*.json)|*.json",
        "csv" => "CSV report (*.csv)|*.csv",
        "db" => "SQLite backup (*.db)|*.db",
        _ => return Err("Unsupported file type.".into()),
    };
    let script=format!("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new(); Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.{class}; $d.Filter='{filter}'; $d.Title='NetSense'; if($d.ShowDialog() -eq 'OK'){{[Console]::Write($d.FileName)}}");
    let path = ps(&script)?;
    Ok(if path.is_empty() { None } else { Some(path) })
}
#[tauri::command]
pub async fn export_report(
    format: String,
    since: u64,
    include_private: bool,
    state: State<'_, Shared>,
) -> Result<Option<String>, String> {
    if !matches!(format.as_str(), "json" | "csv") {
        return Err("Unsupported format.".into());
    }
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path)=choose(true,&format)? else {return Ok(None);};
        let mut r=shared.lock().unwrap();flush(&mut r);
        if let Some(e)=&r.storage_error {return Err(e.clone());}
        let end=now();
        let since=since.max(end.saturating_sub(365*86_400_000));
        let buckets=super::storage::history(&r.db,since,end,&r.settings.target)?;
        let content=if format=="csv" {
            let mut s=String::from("timestamp_ms,download_mbps,upload_mbps,latency_ms,received_bytes,sent_bytes,samples\n");
            for b in buckets {
                let f=|v:Option<f64>|v.map(|x|x.to_string()).unwrap_or_default();
                s.push_str(&format!("{},{},{},{},{},{},{}\n",b.time,f(b.down),f(b.up),f(b.latency),b.rx,b.tx,b.samples));
            }
            s
        } else {
            let mut q=r.db.prepare("SELECT time,detail FROM events WHERE time>=?1 ORDER BY time LIMIT 1000").map_err(|e|e.to_string())?;
            let events=q.query_map([since],|row|Ok((row.get::<_,u64>(0)?,row.get::<_,String>(1)?))).map_err(|e|e.to_string())?
              .collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?
              .into_iter().map(|(t,e)|json!({"time":t,"detail":if include_private{e}else{"Redacted event".into()}})).collect::<Vec<_>>();
            let adapters:Vec<String>=if include_private {
                let mut q=r.db.prepare("SELECT DISTINCT adapter FROM samples WHERE time>=?1").map_err(|e|e.to_string())?;
                let rows=q.query_map([since],|row|row.get(0)).map_err(|e|e.to_string())?;
                rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?
            } else {vec![]};
            let mut q=r.db.prepare("SELECT started,ended,name,summary FROM sessions WHERE started>=?1 ORDER BY started LIMIT 200").map_err(|e|e.to_string())?;
            let runs=q.query_map([since],|row|Ok((row.get::<_,u64>(0)?,row.get::<_,Option<u64>>(1)?,row.get::<_,String>(2)?,row.get::<_,Option<String>>(3)?)))
                .map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?
                .into_iter().map(|(start,end,name,summary)|json!({"started":start,"ended":end,
                    "name":if include_private{name}else{"Session".into()},
                    "summary":summary.and_then(|v|serde_json::from_str::<serde_json::Value>(&v).ok())})).collect::<Vec<_>>();
            serde_json::to_string_pretty(&json!({"product":"NetSense","version":"1.0.0","since":since,"until":end,
              "buckets":buckets,"events":events,"sessions":runs,"adapter_names":adapters,"private_details_included":include_private}))
              .map_err(|e|e.to_string())?
        };
        drop(r);
        std::fs::write(&path,content).map_err(|e|e.to_string())?;
        Ok(Some(path))
    }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn backup_database(state: State<'_, Shared>) -> Result<Option<String>, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = choose(true, "db")? else {
            return Ok(None);
        };
        if Path::new(&path).exists() {
            return Err("Choose a new backup filename.".into());
        }
        let mut r = shared.lock().unwrap();
        flush(&mut r);
        if let Some(e) = &r.storage_error {
            return Err(e.clone());
        }
        let mut dest = Connection::open(&path).map_err(|e| e.to_string())?;
        let b = Backup::new(&r.db, &mut dest).map_err(|e| e.to_string())?;
        b.run_to_completion(128, std::time::Duration::from_millis(10), None)
            .map_err(|e| e.to_string())?;
        Ok(Some(path))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn restore_database(
    confirmed: bool,
    state: State<'_, Shared>,
) -> Result<Option<String>, String> {
    if !confirmed {
        return Err("Restore requires confirmation.".into());
    }
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = choose(false, "db")? else {
            return Ok(None);
        };
        let source = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        source
            .execute_batch("PRAGMA trusted_schema=OFF")
            .map_err(|e| e.to_string())?;
        let check: String = source
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        let version: i64 = source
            .query_row("SELECT MAX(version) FROM migrations", [], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        let executable_schema: i64 = source
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type IN ('trigger','view')",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if check != "ok" || !(3..=4).contains(&version) || executable_schema != 0 {
            return Err("Backup is invalid or uses an unsupported schema.".into());
        }
        let settings = source
            .query_row("SELECT value FROM settings WHERE id=1", [], |row| {
                row.get::<_, String>(0)
            })
            .optional()
            .map_err(|e| e.to_string())?
            .map(|v| serde_json::from_str::<super::Settings>(&v))
            .transpose()
            .map_err(|e| e.to_string())?
            .unwrap_or_else(super::Settings::defaults);
        super::validate_settings(&settings)?;
        let mut r = shared.lock().unwrap();
        flush(&mut r);
        if r.active_session.is_some() {
            return Err("End the active session before restoring.".into());
        }
        let original = r.db.path().ok_or("Database path unavailable")?.to_string();
        if std::fs::canonicalize(&path).ok() == std::fs::canonicalize(&original).ok() {
            return Err("Select a separate backup.".into());
        }
        let safety = format!("{original}.before-restore-{}.db", now());
        {
            let mut dest = Connection::open(&safety).map_err(|e| e.to_string())?;
            Backup::new(&r.db, &mut dest)
                .map_err(|e| e.to_string())?
                .run_to_completion(128, std::time::Duration::from_millis(10), None)
                .map_err(|e| e.to_string())?;
        }
        Backup::new(&source, &mut r.db)
            .map_err(|e| e.to_string())?
            .run_to_completion(128, std::time::Duration::from_millis(10), None)
            .map_err(|e| e.to_string())?;
        super::storage::migrate(&mut r.db)?;
        r.history.clear();
        r.events.clear();
        r.last.clear();
        r.pending.clear();
        r.settings = settings;
        r.session_rx = 0;
        r.session_tx = 0;
        Ok(Some(safety))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn database_size(state: State<'_, Shared>) -> Result<u64, String> {
    let r = state.lock().unwrap();
    let path = r.db.path().ok_or("Database path unavailable")?;
    Ok(["".to_string(), "-wal".into(), "-shm".into()]
        .iter()
        .filter_map(|s| {
            std::fs::metadata(format!("{path}{s}"))
                .ok()
                .map(|m| m.len())
        })
        .sum())
}
#[tauri::command]
pub fn delete_history(confirmed: bool, state: State<'_, Shared>) -> Result<(), String> {
    if !confirmed {
        return Err("Deletion requires confirmation.".into());
    }
    let mut r = state.lock().unwrap();
    if r.active_session.is_some() {
        return Err("End the active session first.".into());
    }
    let tx = r.db.transaction().map_err(|e| e.to_string())?;
    tx.execute_batch("DELETE FROM samples; DELETE FROM rollups; DELETE FROM events; DELETE FROM sessions; DELETE FROM speed_results; DELETE FROM diagnostic_results;").map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    r.pending.clear();
    r.history.clear();
    r.events.clear();
    r.session_rx = 0;
    r.session_tx = 0;
    r.last.clear();
    Ok(())
}
