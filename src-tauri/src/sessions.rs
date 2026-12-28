use super::{flush, now, save_settings, valid_target, Runtime, Settings, Shared};
use rusqlite::params;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::State;

#[tauri::command]
pub fn history_query(
    since: u64,
    until: u64,
    state: State<'_, Shared>,
) -> Result<Vec<super::storage::Bucket>, String> {
    let mut r = state.lock().unwrap();
    flush(&mut r);
    super::storage::history(&r.db, since, until, &r.settings.target)
}
#[tauri::command]
pub fn event_history(since: u64, state: State<'_, Shared>) -> Result<Vec<(u64, String)>, String> {
    let r = state.lock().unwrap();
    let mut q =
        r.db.prepare("SELECT time,detail FROM events WHERE time>=?1 ORDER BY time DESC LIMIT 1000")
            .map_err(|e| e.to_string())?;
    let rows = q
        .query_map([since], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}
fn name_valid(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 80 && !name.chars().any(char::is_control)
}
#[tauri::command]
pub fn save_profile(name: String, state: State<'_, Shared>) -> Result<(), String> {
    if !name_valid(&name) {
        return Err("Enter a profile name of 1–80 characters.".into());
    }
    let r = state.lock().unwrap();
    let value = serde_json::to_string(&r.settings).map_err(|e| e.to_string())?;
    r.db.execute(
        "INSERT OR REPLACE INTO profiles(name,value) VALUES(?1,?2)",
        params![name.trim(), value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub fn profiles(state: State<'_, Shared>) -> Result<Vec<String>, String> {
    let r = state.lock().unwrap();
    let mut q =
        r.db.prepare("SELECT name FROM profiles ORDER BY name")
            .map_err(|e| e.to_string())?;
    let rows = q
        .query_map([], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn apply_profile(name: String, state: State<'_, Shared>) -> Result<(), String> {
    let value = {
        let r = state.lock().unwrap();
        r.db.query_row("SELECT value FROM profiles WHERE name=?1", [name], |row| {
            row.get::<_, String>(0)
        })
        .map_err(|e| e.to_string())?
    };
    let settings: Settings = serde_json::from_str(&value).map_err(|e| e.to_string())?;
    save_settings(settings, state)
}
#[tauri::command]
pub fn delete_profile(name: String, state: State<'_, Shared>) -> Result<(), String> {
    state
        .lock()
        .unwrap()
        .db
        .execute("DELETE FROM profiles WHERE name=?1", [name])
        .map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub fn start_session(name: String, state: State<'_, Shared>) -> Result<i64, String> {
    if !name_valid(&name) {
        return Err("Enter a session name of 1–80 characters.".into());
    }
    let mut r = state.lock().unwrap();
    if r.active_session.is_some() {
        return Err("A session is already active.".into());
    }
    let t = now();
    let target = r.settings.target.clone();
    r.db.execute(
        "INSERT INTO sessions(started,name,target) VALUES(?1,?2,?3)",
        params![t, name, target],
    )
    .map_err(|e| e.to_string())?;
    let id = r.db.last_insert_rowid();
    r.active_session = Some(id);
    r.session_baseline = r.session_rx.saturating_add(r.session_tx);
    Ok(id)
}
fn summarize(r: &Runtime, id: i64) -> Result<Value, String> {
    let (start, end, target): (u64, Option<u64>, String) =
        r.db.query_row(
            "SELECT started,ended,COALESCE(target,'') FROM sessions WHERE id=?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|e| e.to_string())?;
    if !valid_target(&target) {
        return Err("Session target is unavailable.".into());
    }
    let end = end.unwrap_or_else(now);
    let buckets = super::storage::history(&r.db, start, end.max(start + 1), &target)?;
    let rx: u64 = buckets.iter().map(|b| b.rx).sum();
    let tx: u64 = buckets.iter().map(|b| b.tx).sum();
    let mut q=r.db.prepare("SELECT time,latency,attempted FROM samples WHERE time>=?1 AND time<=?2 AND target=?3 ORDER BY time LIMIT 100000").map_err(|e|e.to_string())?;
    let points = q
        .query_map(params![start, end, target], |row| {
            Ok(super::Point {
                time: row.get(0)?,
                latency: row.get(1)?,
                probe_attempted: row.get::<_, Option<bool>>(2)?.unwrap_or(false),
                target: target.clone(),
                ..Default::default()
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let stats = super::diagnostics::statistics(&points, &target);
    let values: Vec<f64> = points.iter().filter_map(|p| p.latency).collect();
    let histogram = [
        values.iter().filter(|&&v| v < 50.0).count(),
        values
            .iter()
            .filter(|&&v| (50.0..100.0).contains(&v))
            .count(),
        values
            .iter()
            .filter(|&&v| (100.0..300.0).contains(&v))
            .count(),
        values.iter().filter(|&&v| v >= 300.0).count(),
    ];
    let interruptions: u64 = r.db.query_row(
        "SELECT COUNT(*) FROM events WHERE time>=?1 AND time<=?2 AND detail='Selected connection lost'",
        params![start, end], |row| row.get(0),
    ).map_err(|e| e.to_string())?;
    let recent: Vec<_> = r
        .history
        .iter()
        .filter(|p| p.time >= start && p.time <= end)
        .cloned()
        .collect();
    let findings: Vec<_> = super::diagnostics::findings(&recent, &r.settings, &[])
        .into_iter()
        .map(|f| {
            json!({"symptom":f.symptom,"possibility":f.possibility,
            "action":f.action,"confidence":f.confidence,"limitation":f.limitation})
        })
        .collect();
    let events: u64 =
        r.db.query_row(
            "SELECT COUNT(*) FROM events WHERE time>=?1 AND time<=?2",
            params![start, end],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(
        json!({"started":start,"ended":end,"duration_seconds":end.saturating_sub(start)/1000,
        "download_bytes":rx,"upload_bytes":tx,"latency_samples":values.len(),
        "median_ms":super::diagnostics::percentile(&values,0.5),
        "p95_ms":super::diagnostics::percentile(&values,0.95),
        "peak_ms":super::diagnostics::percentile(&values,1.0),
        "probe_attempts":stats.attempts,"timeout_percent":stats.timeout_percent,"jitter_ms":stats.jitter,
        "latency_histogram":{"below_50_ms":histogram[0],"50_to_99_ms":histogram[1],
          "100_to_299_ms":histogram[2],"300_ms_and_above":histogram[3]},
        "event_count":events,"connection_interruptions":interruptions,"findings":findings,
        "latency_note":"Statistics use retained raw samples, up to 100000. Older minute aggregates are excluded. Findings use recent in-memory samples."}),
    )
}
#[tauri::command]
pub fn end_session(state: State<'_, Shared>) -> Result<Value, String> {
    let mut r = state.lock().unwrap();
    let id = r.active_session.ok_or("No session is active.")?;
    flush(&mut r);
    if let Some(e) = &r.storage_error {
        return Err(e.clone());
    }
    r.db.execute(
        "UPDATE sessions SET ended=?1 WHERE id=?2",
        params![now(), id],
    )
    .map_err(|e| e.to_string())?;
    let summary = summarize(&r, id)?;
    r.db.execute(
        "UPDATE sessions SET summary=?1 WHERE id=?2",
        params![summary.to_string(), id],
    )
    .map_err(|e| e.to_string())?;
    r.active_session = None;
    Ok(summary)
}
#[derive(Serialize)]
pub struct Session {
    id: i64,
    name: String,
    started: u64,
    ended: Option<u64>,
    summary: Option<Value>,
}
#[tauri::command]
pub fn session_list(state: State<'_, Shared>) -> Result<Vec<Session>, String> {
    let r = state.lock().unwrap();
    let mut q =
        r.db.prepare(
            "SELECT id,name,started,ended,summary FROM sessions ORDER BY started DESC LIMIT 200",
        )
        .map_err(|e| e.to_string())?;
    let rows = q
        .query_map([], |row| {
            Ok(Session {
                id: row.get(0)?,
                name: row.get(1)?,
                started: row.get(2)?,
                ended: row.get(3)?,
                summary: row
                    .get::<_, Option<String>>(4)?
                    .and_then(|v| serde_json::from_str(&v).ok()),
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}
