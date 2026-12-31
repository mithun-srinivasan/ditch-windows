//! Where ditch-windows keeps its own (non-backup) state.

use std::path::{Path, PathBuf};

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
    if let Some(found) = find_repo() {
        return Ok(found);
    }
    Ok(home_dir()?.join(REPO_NAME))
}

/// Name of the folder that holds the backups on a drive.
pub const REPO_NAME: &str = "ditch-windows-repo";

/// Looks for backups on drives that are plugged in, so that nobody has to know
/// where Linux put the USB drive.
fn find_repo() -> Option<PathBuf> {
    let user = std::env::var("USER").unwrap_or_default();
    let places = if cfg!(windows) {
        Vec::new()
    } else {
        vec![
            PathBuf::from("/run/media").join(&user),
            PathBuf::from("/media").join(&user),
            PathBuf::from("/media"),
            PathBuf::from("/mnt"),
        ]
    };
    find_repo_in(&places)
}

/// Finds the first drive below `places` with backups on it.
fn find_repo_in(places: &[PathBuf]) -> Option<PathBuf> {
    places
        .iter()
        .filter_map(|place| std::fs::read_dir(place).ok())
        .flat_map(|drives| drives.flatten())
        .map(|drive| drive.path().join(REPO_NAME))
        .find(|folder| is_repo(folder))
}

/// Whether a folder is a restic repository.
pub fn is_repo(folder: &Path) -> bool {
    folder.join("config").is_file() && folder.join("snapshots").is_dir()
}

/// Whether a path is on the drive that a reinstall erases.
pub fn on_windows_drive(path: &Path) -> bool {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    cfg!(windows)
        && path
            .to_string_lossy()
            .get(..2)
            .is_some_and(|d| d.eq_ignore_ascii_case(&drive))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_backups_on_a_drive() {
        let dir = tempfile::tempdir().unwrap();
        let places = [dir.path().join("nothing"), dir.path().to_path_buf()];
        let repo = dir.path().join("USB").join(REPO_NAME);
        std::fs::create_dir_all(repo.join("snapshots")).unwrap();
        assert_eq!(find_repo_in(&places), None, "not a repository yet");
        std::fs::write(repo.join("config"), "x").unwrap();
        assert_eq!(find_repo_in(&places), Some(repo));
    }
}
