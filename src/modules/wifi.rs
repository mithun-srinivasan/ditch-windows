//! Saved Wi-Fi networks. Passwords exist in plain text only inside a private
//! folder that is zeroed right after use, and in the encrypted repository.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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
    fn preview(&self, e: &Engine, dir: &Path, status: &ModuleStatus) -> Result<ModulePreview> {
        preview(e, dir, status)
    }

    /// Adds each network back with `netsh`. For everyone when run as
    /// administrator, otherwise for the current user.
    fn restore(&self, e: &Engine, _: &Path, status: &ModuleStatus) -> Result<Restored> {
        let mut result = Restored::default();
        let Some((_secret, files)) = fetch(e, status)? else {
            return Ok(result);
        };
        if !cfg!(windows) {
            return add_with_nmcli(&files);
        }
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
    // This file lists names only.
    util::write_json(
        &dir.join("wifi.json"),
        &Saved {
            captured_at: Utc::now(),
            count: names.len(),
            profiles: names,
        },
    )?;
    // The passwords go straight into the encrypted repository.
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

/// Counts the networks and checks that their snapshot is still there.
pub fn preview(e: &Engine, dir: &Path, status: &ModuleStatus) -> Result<ModulePreview> {
    let saved: Saved = util::read_json(&dir.join("wifi.json"))?;
    let missing = "the saved networks are missing from this backup";
    match status.snapshots.first() {
        Some(id) => drop(e.restic.source_of(id).context(missing)?),
        None if saved.profiles.is_empty() => {}
        None => bail!(missing),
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
    let failed = e.restic.restore(id, &source, secret.path(), &|_| {})?;
    if let Some(problem) = failed.first() {
        bail!("could not read every network: {problem}");
    }
    let files = profiles_in(secret.path());
    if files.is_empty() {
        bail!("the backup contains no network files");
    }
    Ok(Some((secret, files)))
}

/// What Linux needs to know about a network.
#[derive(Debug, Default, PartialEq)]
struct Network {
    /// Windows' name for the saved network, which is nearly always the same.
    name: String,
    /// The name that the network sends out.
    ssid: String,
    /// Windows' name for the kind of security, such as `WPA2PSK`.
    security: String,
    /// How data is encrypted, such as `AES`. `WEP` hides behind `open` security.
    encryption: String,
    /// True when the password only works on the old PC.
    tied: bool,
    /// The password. `None` when it is missing or tied to the old PC.
    key: Option<String>,
    /// True when the network does not announce itself.
    hidden: bool,
}

/// Reads one exported profile.
fn read_network(path: &Path) -> Result<Network> {
    let text = fs::read_to_string(path)?;
    let doc = roxmltree::Document::parse(text.trim_start_matches('\u{feff}'))?;
    let find = |tag: &str| {
        doc.descendants()
            .find(|n| n.tag_name().name() == tag)
            .and_then(|n| n.text())
            .map(|t| t.to_string())
    };
    // The first of these is Windows' own name for it.
    let name = find("name").context("no name")?;
    // The profile has a name of its own; the network's is inside <SSID>.
    let ssid = doc
        .descendants()
        .find(|n| n.tag_name().name() == "SSID")
        .and_then(|n| n.children().find(|c| c.tag_name().name() == "name"))
        .and_then(|n| n.text())
        .map_or_else(|| name.clone(), String::from);
    let tied = find("protected").as_deref().map(str::trim) == Some("true");
    Ok(Network {
        name: name.trim().to_string(),
        ssid,
        security: find("authentication").unwrap_or_default(),
        encryption: find("encryption").unwrap_or_default(),
        tied,
        key: find("keyMaterial").filter(|_| !tied),
        hidden: find("nonBroadcast").as_deref() == Some("true"),
    })
}

/// The `nmcli` arguments that add a network, or why it has to be added by hand.
fn nmcli_args(n: &Network) -> Result<Vec<String>> {
    let kind = match n.security.as_str() {
        // An old kind of password that `nmcli` would silently leave out.
        "open" if n.encryption == "WEP" => bail!("WEP security has to be set up by hand"),
        "open" => None,
        "WPAPSK" | "WPA2PSK" => Some("wpa-psk"),
        "WPA3SAE" => Some("sae"),
        other => bail!("{other} security has to be set up by hand"),
    };
    let mut args: Vec<String> = ["connection", "add", "type", "wifi", "con-name", &n.ssid]
        .into_iter()
        .chain(["ssid", &n.ssid])
        .map(String::from)
        .collect();
    if n.hidden {
        args.extend(["802-11-wireless.hidden".into(), "yes".into()]);
    }
    if let Some(kind) = kind {
        let key = n.key.clone().context("its password was not saved")?;
        args.extend(["wifi-sec.key-mgmt".into(), kind.into()]);
        args.extend(["wifi-sec.psk".into(), key]);
    }
    Ok(args)
}

/// Adds the networks to NetworkManager, which most desktops use.
fn add_with_nmcli(files: &[PathBuf]) -> Result<Restored> {
    let nmcli = proc::which("nmcli")
        .context("NetworkManager was not found, so the networks have to be added by hand")?;
    let run = |args: &[String]| proc::run(Command::new(&nmcli).args(args), |_| true);
    let mut result = Restored::default();
    let (mut added, mut known) = (0, 0);
    for file in files {
        let (name, _) = read_profile(file);
        let outcome = read_network(file).and_then(|network| {
            let show = ["connection", "show", "id", &network.ssid].map(String::from);
            // NetworkManager would happily add the same network twice.
            if run(&show)?.ok() {
                known += 1;
                return Ok(());
            }
            let out = run(&nmcli_args(&network)?)?;
            if !out.ok() {
                bail!("{}", out.message());
            }
            added += 1;
            Ok(())
        });
        match outcome {
            Err(e) if e.is::<proc::Cancelled>() => return Err(e),
            Err(e) => result.warnings.push(format!("{name}: {e:#}")),
            Ok(()) => {}
        }
    }
    result.notes.push(format!(
        "{} added, {known} already there",
        count(added, "network")
    ));
    Ok(result)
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
    match read_network(path) {
        Ok(n) => (n.name, !n.tied),
        Err(_) => {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            (stem.into_owned(), true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_networks_for_linux() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.xml");
        fs::write(&file, r#"<WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>Home 2</name><SSIDConfig><SSID><hex>486F6D65</hex><name>Home</name></SSID><nonBroadcast>true</nonBroadcast></SSIDConfig><MSM><security><authEncryption><authentication>WPA2PSK</authentication></authEncryption><sharedKey><protected>false</protected><keyMaterial>pass word</keyMaterial></sharedKey></security></MSM></WLANProfile>"#).unwrap();
        let network = read_network(&file).unwrap();
        assert_eq!(
            nmcli_args(&network).unwrap().join("|"),
            "connection|add|type|wifi|con-name|Home|ssid|Home|802-11-wireless.hidden|yes|wifi-sec.key-mgmt|wpa-psk|wifi-sec.psk|pass word"
        );
        let with = |security: &str, key: Option<&str>| Network {
            ssid: "x".into(),
            security: security.into(),
            key: key.map(String::from),
            ..Default::default()
        };
        assert!(nmcli_args(&with("open", None)).is_ok());
        let wep = Network {
            encryption: "WEP".into(),
            ..with("open", Some("12345"))
        };
        assert!(nmcli_args(&wep).is_err(), "it would lose its password");
        assert!(nmcli_args(&with("WPA2PSK", None)).is_err());
        assert!(nmcli_args(&with("WPA2", None)).is_err(), "company network");
    }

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
