//! Saved Wi-Fi networks. Passwords exist in plain text only inside a private
//! folder that is zeroed right after use, and in the encrypted repository.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::{Captured, Module, Restored};
use crate::engine::{Engine, ModulePreview, SecretDir};
use crate::manifest::ModuleStatus;
use crate::restic::BackupOptions;
use crate::util::{self, count, null_default};
use crate::{platform, proc};

/// The `wifi` module.
pub struct Wifi;

/// Contents of `wifi.json`. It holds names only, never passwords.
#[derive(Debug, Serialize, Deserialize)]
pub struct Saved {
    /// When the networks were saved.
    captured_at: DateTime<Utc>,
    /// Names of the networks.
    #[serde(default, deserialize_with = "null_default")]
    profiles: Vec<String>,
    /// How many there are.
    #[serde(default)]
    count: usize,
}

/// Joins `key=` and a path without assuming the path is valid Unicode.
fn arg(key: &str, path: &Path) -> OsString {
    let mut out = OsString::from(key);
    out.push(path);
    out
}

impl Module for Wifi {
    fn name(&self) -> &'static str {
        "wifi"
    }

    /// Exports the networks with `netsh`, then stores them encrypted.
    fn backup(&self, e: &Engine, id: &str, dir: &Path) -> Result<Captured> {
        let secret = SecretDir::new(e)?;
        let out = proc::run(
            proc::system_tool("netsh")
                .args(["wlan", "export", "profile", "key=clear"])
                .arg(arg("folder=", secret.path())),
            |_| true,
        )?;
        store(e, id, dir, &secret).map(|mut c| {
            if c.items == 0 && !out.ok() {
                // Desktops without a Wi-Fi card end up here.
                c.details = "no Wi-Fi networks on this PC".into();
            }
            c
        })
    }

    /// Same as the shared [`preview`].
    fn preview(&self, _: &Engine, dir: &Path, status: &ModuleStatus) -> Result<ModulePreview> {
        preview(dir, status)
    }

    /// Adds each network back with `netsh`. For everyone when run as
    /// administrator, otherwise for the current user.
    fn restore(&self, e: &Engine, _: &Path, status: &ModuleStatus) -> Result<Restored> {
        let mut result = Restored::default();
        let Some((_secret, files)) = fetch(e, status)? else {
            return Ok(result);
        };
        let scope = if platform::is_elevated() {
            "user=all"
        } else {
            "user=current"
        };
        let mut added = 0;
        for file in &files {
            let (name, _) = read_profile(file);
            let out = proc::run(
                proc::system_tool("netsh")
                    .args(["wlan", "add", "profile"])
                    .arg(arg("filename=", file))
                    .arg(scope),
                |_| true,
            )?;
            if out.ok() {
                added += 1;
            } else {
                result.warnings.push(format!("{name}: {}", out.message()));
            }
        }
        result
            .notes
            .push(format!("{} added", count(added, "network")));
        Ok(result)
    }
}

/// Saves the exported profiles in `secret` to the encrypted repository and
/// writes only network names to `dir`.
pub fn store(e: &Engine, id: &str, dir: &Path, secret: &SecretDir) -> Result<Captured> {
    let files = profiles_in(secret.path());
    let mut names = Vec::new();
    let mut captured = Captured::default();
    let mut locked = 0;
    for file in &files {
        let (name, readable) = read_profile(file);
        names.push(name);
        locked += usize::from(!readable);
    }
    names.sort();
    captured.items = names.len();
    captured.details = count(names.len(), "network");
    if locked > 0 {
        captured.warnings.push(format!(
            "Windows did not hand over the password of {}; run as administrator to include it",
            count(locked, "network")
        ));
    }
    util::write_json(
        &dir.join("wifi.json"),
        &Saved {
            captured_at: Utc::now(),
            count: names.len(),
            profiles: names,
        },
    )?;
    if !files.is_empty() {
        let mut tags = e.tags(id, "wifi");
        tags.push("module=wifi".into());
        let saved = e.restic.backup(
            &[secret.path().to_path_buf()],
            &BackupOptions {
                tags,
                excludes: &[],
                vss: false,
            },
            &|_| {},
        )?;
        if let Some(problem) = saved.unreadable.first() {
            bail!("could not save every network: {problem}");
        }
        captured.snapshots.push(saved.snapshot);
    }
    Ok(captured)
}

/// Counts the networks and checks that their snapshot is recorded.
pub fn preview(dir: &Path, status: &ModuleStatus) -> Result<ModulePreview> {
    let saved: Saved = util::read_json(&dir.join("wifi.json"))?;
    if !saved.profiles.is_empty() && status.snapshots.is_empty() {
        bail!("the saved networks are missing from this backup");
    }
    Ok(ModulePreview {
        details: count(saved.profiles.len(), "network"),
        ..Default::default()
    })
}

/// Brings the profiles back into a secret folder.
pub fn fetch(e: &Engine, status: &ModuleStatus) -> Result<Option<(SecretDir, Vec<PathBuf>)>> {
    let Some(id) = status.snapshots.first() else {
        return Ok(None);
    };
    let secret = SecretDir::new(e)?;
    let source = e.restic.source_of(id)?;
    e.restic.restore(id, &source, secret.path(), &|_| {})?;
    let files = profiles_in(secret.path());
    if files.is_empty() {
        bail!("the backup contains no network files");
    }
    Ok(Some((secret, files)))
}

/// The exported `.xml` files in a folder, sorted.
fn profiles_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<_> = WalkDir::new(dir)
        .into_iter()
        .flatten()
        .filter(|f| f.file_type().is_file())
        .map(|f| f.into_path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")))
        .collect();
    out.sort();
    out
}

/// Returns the network name and whether its password is usable elsewhere.
fn read_profile(path: &Path) -> (String, bool) {
    parse_profile(path).unwrap_or_else(|_| {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        (stem.into_owned(), true)
    })
}

/// Reads the name, and whether the password is tied to the old PC.
fn parse_profile(path: &Path) -> Result<(String, bool)> {
    let text = fs::read_to_string(path)?;
    let doc = roxmltree::Document::parse(text.trim_start_matches('\u{feff}'))?;
    // The first element with this name, whatever its namespace.
    let find = |tag: &str| {
        doc.descendants()
            .find(|n| n.tag_name().name() == tag)
            .and_then(|n| n.text())
            .map(str::trim)
    };
    let name = find("name").context("no name")?.to_string();
    Ok((name, find("protected") != Some("true")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_name_and_password_state() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.xml");
        let write = |protected: &str| {
            fs::write(&file, format!("<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>Café &amp; Co</name><MSM><protected>{protected}</protected></MSM></WLANProfile>")).unwrap();
        };
        write("false");
        assert_eq!(read_profile(&file), ("Café & Co".into(), true));
        write("true");
        assert!(!read_profile(&file).1);
        fs::write(&file, "broken").unwrap();
        assert_eq!(read_profile(&file).0, "a");
    }
}
