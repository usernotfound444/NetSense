#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::process::{Command, Output};
const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "NetSense.dev.chandan.netsense";
fn reg(args: &[&str]) -> Result<Output, String> {
    let mut c = Command::new(super::system_tool("reg.exe"));
    #[cfg(windows)]
    c.creation_flags(0x08000000);
    c.args(args).output().map_err(|e| e.to_string())
}
fn executable() -> Result<String, String> {
    let path = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" --startup", path.display()))
}
#[tauri::command]
pub fn startup_enabled() -> Result<bool, String> {
    let o = reg(&["query", KEY, "/v", VALUE])?;
    if !o.status.success() {
        return Ok(false);
    }
    Ok(String::from_utf8_lossy(&o.stdout).contains(&executable()?))
}
#[tauri::command]
pub fn set_startup(enabled: bool, confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("Startup changes require confirmation.".into());
    }
    let current = reg(&["query", KEY, "/v", VALUE])?;
    let exe = executable()?;
    if current.status.success() && !String::from_utf8_lossy(&current.stdout).contains(&exe) {
        return Err("A different NetSense installation owns this startup entry.".into());
    }
    let result = if enabled {
        reg(&["add", KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &exe, "/f"])?
    } else if current.status.success() {
        reg(&["delete", KEY, "/v", VALUE, "/f"])?
    } else {
        return Ok(());
    };
    if !result.status.success() {
        return Err("Windows could not update the current-user startup entry.".into());
    }
    Ok(())
}
