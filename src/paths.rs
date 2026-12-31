//! Where ditch-windows keeps its own (non-backup) state.

use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::Utc;

/// Per-user data folder. `DITCH_WINDOWS_HOME` overrides it.
pub fn app_dir() -> PathBuf {
    if let Some(dir) = env_path("DITCH_WINDOWS_HOME") {
        return dir;
    }
    if let Some(dir) = env_path("APPDATA") {
        return dir.join("ditch-windows");
    }
    env_path("HOME")
        .unwrap_or_default()
        .join(".config")
        .join("ditch-windows")
}

/// An environment variable as a path. Empty counts as not set.
pub fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The user's home folder, such as `C:\Users\name`.
pub fn home_dir() -> Result<PathBuf> {
    env_path("USERPROFILE")
        .or_else(|| env_path("HOME"))
        .context("could not find your home folder (USERPROFILE is not set)")
}

/// Where the settings are stored.
pub fn config_file() -> PathBuf {
    app_dir().join("config.yaml")
}

/// Where the daily logs are written.
pub fn logs_dir() -> PathBuf {
    app_dir().join("logs")
}

/// Things a restore leaves for you to read, such as the manual app list.
pub fn restored_dir() -> PathBuf {
    app_dir().join("restored")
}

/// The location suggested on first use. It is on the Windows drive, so the
/// program warns that it has to be copied away before a reinstall.
pub fn default_repo() -> Result<PathBuf> {
    Ok(home_dir()?.join("ditch-windows-repo"))
}

/// Sortable, readable backup identifier, e.g. `20261230T181500Z-a1b2c3`.
pub fn new_backup_id() -> Result<String> {
    let mut buf = [0u8; 3];
    getrandom::fill(&mut buf).map_err(|e| anyhow::anyhow!("random source: {e}"))?;
    Ok(format!(
        "{}-{}",
        Utc::now().format("%Y%m%dT%H%M%SZ"),
        crate::util::hex(&buf)
    ))
}
