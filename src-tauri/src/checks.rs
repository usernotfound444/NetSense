use super::{network, ping, Shared};
use serde::Serialize;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    net::ToSocketAddrs,
    process::{Command, Stdio},
    time::Instant,
};
use tauri::State;

#[derive(Serialize)]
pub struct Stage {
    name: String,
    status: String,
    detail: String,
}
fn stage(name: &str, status: &str, detail: impl Into<String>) -> Stage {
    Stage {
        name: name.into(),
        status: status.into(),
        detail: detail.into(),
    }
}
#[tauri::command]
pub async fn run_diagnostics(state: State<'_, Shared>) -> Result<Vec<Stage>, String> {
    let settings = state.lock().unwrap().settings.clone();
    let (stats, events) = {
        let r = state.lock().unwrap();
        (
            super::diagnostics::statistics(&r.history, &settings.target),
            r.events.len(),
        )
    };
    let stages = tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::new();
        let adapters = network::adapters()?;
        let chosen = adapters.iter().find(|a| {
            a.up && if settings.adapter.is_empty() {
                a.default_route
            } else {
                a.name == settings.adapter
            }
        });
        match chosen {
            Some(a) => {
                out.push(stage(
                    "Adapter",
                    "Passed",
                    format!("{} · {}", a.name, a.kind),
                ));
                out.push(stage(
                    "Local addresses",
                    if a.addresses.is_empty() {
                        "Warning"
                    } else {
                        "Passed"
                    },
                    if a.addresses.is_empty() {
                        "No address reported.".into()
                    } else {
                        a.addresses.join(", ")
                    },
                ));
                if settings.external {
                    match a
                        .gateways
                        .iter()
                        .find(|g| g.parse::<std::net::Ipv4Addr>().is_ok())
                    {
                        Some(g) => out.push(match ping(g) {
                            Some(ms) => stage("Gateway ICMP", "Passed", format!("{ms:.0} ms")),
                            None => stage(
                                "Gateway ICMP",
                                "Warning",
                                "No echo reply. The gateway may filter ICMP.",
                            ),
                        }),
                        None => out.push(stage(
                            "Gateway ICMP",
                            "Not applicable",
                            "No IPv4 gateway reported.",
                        )),
                    }
                } else {
                    out.push(stage(
                        "Gateway ICMP",
                        "Not applicable",
                        "Probes are disabled.",
                    ));
                }
            }
            None => out.push(stage(
                "Adapter",
                "Warning",
                "The selected route is unavailable. Other interfaces may still be active.",
            )),
        }
        if settings.external {
            out.push(match ping(&settings.target) {
                Some(ms) => stage(
                    "Endpoint ICMP",
                    "Passed",
                    format!("{} · {ms:.0} ms", settings.target),
                ),
                None => stage(
                    "Endpoint ICMP",
                    "Warning",
                    "No echo reply. This does not establish that internet access is down.",
                ),
            });
            let t = Instant::now();
            out.push(match ("example.com", 443).to_socket_addrs() {
                Ok(a) => stage(
                    "System DNS",
                    "Passed",
                    format!("{} addresses in {} ms", a.count(), t.elapsed().as_millis()),
                ),
                Err(_) => stage(
                    "System DNS",
                    "Failed",
                    "Windows could not resolve example.com.",
                ),
            });
            let mut c = Command::new(super::system_tool("curl.exe"));
            #[cfg(windows)]
            c.creation_flags(0x08000000);
            let status = c
                .args([
                    "-q",
                    "--silent",
                    "--fail",
                    "--head",
                    "--max-time",
                    "8",
                    "--proto",
                    "=https",
                    "--output",
                    "NUL",
                    "https://example.com/",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            out.push(match status {
                Ok(s) if s.success() => stage(
                    "HTTPS",
                    "Passed",
                    "An HTTPS HEAD request to example.com succeeded.",
                ),
                Ok(_) => stage(
                    "HTTPS",
                    "Warning",
                    "The example.com HTTPS check failed. Other sites may work.",
                ),
                Err(_) => stage(
                    "HTTPS",
                    "Unavailable",
                    "Windows curl.exe could not be started.",
                ),
            });
        } else {
            out.push(stage(
                "External checks",
                "Not applicable",
                "External probes are disabled in settings.",
            ));
        }
        out.push(stage(
            "Recent latency",
            if stats.attempts == 0 {
                "Unavailable"
            } else if stats.successes < stats.attempts {
                "Warning"
            } else {
                "Passed"
            },
            format!(
                "{} successful replies from {} attempts in the recent window.",
                stats.successes, stats.attempts
            ),
        ));
        out.push(stage(
            "Recent events",
            "Passed",
            format!("{events} events in the current in-memory window."),
        ));
        Ok::<Vec<Stage>, String>(out)
    })
    .await
    .map_err(|e| e.to_string())??;
    let summary = stages
        .iter()
        .map(|s| serde_json::json!({"name":s.name,"status":s.status}))
        .collect::<Vec<_>>();
    let r = state.lock().unwrap();
    r.db.execute(
        "INSERT INTO diagnostic_results(time,kind,value) VALUES(?1,'connection',?2)",
        rusqlite::params![
            super::now(),
            serde_json::to_string(&summary).map_err(|e| e.to_string())?
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(stages)
}
