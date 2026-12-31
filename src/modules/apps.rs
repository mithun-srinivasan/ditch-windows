//! Installed programs, through winget. On Linux, [`flatpak`] installs them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Captured, Module, Restored, flatpak};
use crate::engine::{Engine, ModulePreview};
use crate::manifest::ModuleStatus;
use crate::platform::{self, Program};
use crate::restore_files::write_checklist;
use crate::util::{self, count, null_default};
use crate::{paths, proc};

/// The `winget` module.
pub struct Apps;

/// The file written by `winget export`.
#[derive(Debug, Default, Deserialize)]
struct Export {
    /// The catalogs the apps come from.
    #[serde(default, rename = "Sources", alias = "sources")]
    sources: Vec<Source>,
}

/// One catalog, such as `winget` or `msstore`.
#[derive(Debug, Deserialize)]
struct Source {
    /// The apps found in it.
    #[serde(default, rename = "Packages", alias = "packages")]
    packages: Vec<Package>,
    /// Describes the catalog.
    #[serde(default, rename = "SourceDetails", alias = "sourceDetails")]
    details: SourceDetails,
}

/// One app that winget can install.
#[derive(Debug, Deserialize)]
struct Package {
    /// winget's id, such as `Git.Git`.
    #[serde(rename = "PackageIdentifier", alias = "packageIdentifier")]
    id: String,
    /// The version that was installed.
    #[serde(default, rename = "Version", alias = "version")]
    version: String,
}

/// The part of a catalog's description that is used.
#[derive(Debug, Default, Deserialize)]
struct SourceDetails {
    /// Name of the catalog.
    #[serde(default, rename = "Name", alias = "name")]
    name: String,
}

/// One app in the inventory.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct App {
    /// Name for people.
    name: String,
    /// Installed version, when known.
    #[serde(skip_serializing_if = "String::is_empty")]
    version: String,
    /// Who makes it, when known.
    #[serde(skip_serializing_if = "String::is_empty")]
    publisher: String,
    /// Id in its package manager. Empty for apps installed by hand.
    #[serde(skip_serializing_if = "String::is_empty")]
    package_id: String,
    /// Where it came from: `winget`, `store`, `scoop`, `choco` or `manual`.
    install_source: String,
}

/// Every app that was found, grouped by how it can be reinstalled.
#[derive(Debug, Serialize, Deserialize)]
struct Inventory {
    /// When the list was made.
    captured_at: DateTime<Utc>,
    /// From the winget catalog.
    #[serde(default, deserialize_with = "null_default")]
    winget: Vec<App>,
    /// From the Microsoft Store.
    #[serde(default, deserialize_with = "null_default")]
    store: Vec<App>,
    /// From Scoop. Listed, but not reinstalled.
    #[serde(default, deserialize_with = "null_default")]
    scoop: Vec<App>,
    /// From Chocolatey. Listed, but not reinstalled.
    #[serde(default, deserialize_with = "null_default")]
    choco: Vec<App>,
    /// Known to no package manager.
    #[serde(default, deserialize_with = "null_default")]
    manual: Vec<App>,
}

impl Inventory {
    /// Names of the apps that winget does not manage. Linux has neither Scoop
    /// nor Chocolatey, so those go on the checklist too.
    fn others(&self) -> Vec<String> {
        [&self.manual, &self.scoop, &self.choco]
            .into_iter()
            .flatten()
            .map(|app| app.name.clone())
            .collect()
    }
}

/// The winget command, or an error that says how to get it.
fn winget() -> Result<Command> {
    let path = proc::which("winget")
        .context("winget was not found; install \"App Installer\" from the Microsoft Store")?;
    Ok(Command::new(path))
}

impl Module for Apps {
    fn name(&self) -> &'static str {
        "winget"
    }

    /// Exports winget's list, then adds what winget does not know.
    fn backup(&self, e: &Engine, _id: &str, dir: &Path) -> Result<Captured> {
        let export_path = dir.join("apps.json");
        e.say("Asking winget which apps it can reinstall (about a minute)");
        let out = proc::run(
            winget()?
                .args(["export", "--include-versions", "--accept-source-agreements"])
                .args(["--disable-interactivity", "--output"])
                .arg(&export_path),
            |_| true,
        )?;
        // winget also returns an error code when some apps are simply unknown
        // to it, so the export file decides whether this worked.
        if !export_path.is_file() {
            bail!("winget could not export your apps: {}", out.message());
        }
        let export: Export = util::read_json(&export_path)?;
        let inventory = Inventory {
            scoop: folder_names(e.home.join("scoop/apps"), "scoop"),
            choco: paths::env_path("ProgramData")
                .map(|p| folder_names(p.join("chocolatey/lib"), "choco"))
                .unwrap_or_default(),
            ..build_inventory(
                &export,
                &unavailable(&out.stdout),
                &platform::installed_programs(),
            )
        };
        util::write_json(&dir.join("inventory.json"), &inventory)?;
        util::write_atomic(
            &dir.join("manual-reinstall.md"),
            checklist(&inventory).as_bytes(),
        )?;
        let auto = inventory.winget.len() + inventory.store.len();
        let by_hand = inventory.manual.len();
        Ok(Captured {
            items: auto + by_hand + inventory.scoop.len() + inventory.choco.len(),
            details: format!(
                "{} winget can reinstall, {by_hand} to install by hand",
                auto
            ),
            ..Default::default()
        })
    }

    /// Counts the apps and says which versions would be installed.
    fn preview(&self, e: &Engine, dir: &Path, _: &ModuleStatus) -> Result<ModulePreview> {
        let export: Export = util::read_json(&dir.join("apps.json"))?;
        let inventory: Inventory = util::read_json(&dir.join("inventory.json"))?;
        if !cfg!(windows) {
            return Ok(flatpak::preview(&ids(&export), inventory.others().len()));
        }
        let packages: usize = export.sources.iter().map(|s| s.packages.len()).sum();
        let mut notes = vec![if e.config.pin_app_versions {
            "Installs the exact versions from the backup".to_string()
        } else {
            "Installs the latest versions".to_string()
        }];
        if !inventory.manual.is_empty() {
            notes.push(format!(
                "{} not available from winget; you get a checklist",
                count(inventory.manual.len(), "app")
            ));
        }
        Ok(ModulePreview {
            details: format!("{} to install with winget", count(packages, "app")),
            notes,
            ..Default::default()
        })
    }

    /// Writes the checklist first, so that it is there even if winget fails,
    /// then lets winget install the rest.
    fn restore(&self, e: &Engine, dir: &Path, _: &ModuleStatus) -> Result<Restored> {
        if !cfg!(windows) {
            let export: Export = util::read_json(&dir.join("apps.json"))?;
            let inventory: Inventory = util::read_json(&dir.join("inventory.json"))?;
            return flatpak::restore(e, &ids(&export), &inventory.others());
        }
        let mut result = Restored::default();
        let list = paths::restored_dir().join("apps-to-install-by-hand.md");
        fs::read(dir.join("manual-reinstall.md"))
            .context("read the app checklist")
            .and_then(|text| write_checklist(&list, &text))?;
        result
            .notes
            .push(format!("Checklist of other apps: {}", list.display()));

        let export: Export = util::read_json(&dir.join("apps.json"))?;
        // There may be nothing for winget to do.
        if export.sources.iter().all(|s| s.packages.is_empty()) {
            return Ok(result);
        }
        // Keep what is installed, and go on when an app is no longer available.
        let mut cmd = winget()?;
        cmd.args([
            "import",
            "--accept-package-agreements",
            "--accept-source-agreements",
        ])
        .args([
            "--ignore-unavailable",
            "--disable-interactivity",
            "--no-upgrade",
        ]);
        if !e.config.pin_app_versions {
            cmd.arg("--ignore-versions");
        }
        cmd.arg("--import-file").arg(dir.join("apps.json"));
        e.say("Installing apps. This can take a long time");
        let out = proc::run(&mut cmd, |line| {
            if let Some(text) = readable(line) {
                e.say(text);
            }
            true
        })?;
        if out.ok() {
            result
                .notes
                .insert(0, "winget finished installing apps".into());
        } else {
            result.warnings.push(format!(
                "winget reported that some apps were not installed ({}). Run this restore again to retry them; the log has the details",
                out.message()
            ));
        }
        Ok(result)
    }
}

/// The winget ids in an export.
fn ids(export: &Export) -> Vec<String> {
    export
        .sources
        .iter()
        .flat_map(|s| s.packages.iter().map(|p| p.id.clone()))
        .collect()
}

/// Drops winget's spinner and progress bar frames.
fn readable(line: &str) -> Option<String> {
    let text = line.rsplit('\r').find(|s| !s.trim().is_empty())?.trim();
    let noise = text.contains(['█', '▒']) || !text.chars().any(char::is_alphabetic);
    (!noise).then(|| util::truncate(text, 200))
}

/// `winget export` prints one "…not available from any source: NAME" line per
/// app it cannot reinstall. The sentence is translated, so rely on the colon.
fn unavailable(stdout: &str) -> Vec<String> {
    stdout
        .split(['\n', '\r'])
        .filter_map(|l| l.split_once(": ").or_else(|| l.split_once('：')))
        .map(|(_, name)| name.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect()
}

/// Combines winget's export with the names it could not match, looking up
/// version and publisher in the list of installed programs.
fn build_inventory(export: &Export, unavailable: &[String], installed: &[Program]) -> Inventory {
    let known: BTreeMap<String, &Program> = installed
        .iter()
        .map(|p| (p.name.to_lowercase(), p))
        .collect();
    // Store apps come from their own catalog; all others are winget's.
    let packages = |store: bool| -> Vec<App> {
        export
            .sources
            .iter()
            .filter(|s| s.details.name.eq_ignore_ascii_case("msstore") == store)
            .flat_map(|s| &s.packages)
            .map(|p| App {
                name: p.id.clone(),
                version: p.version.clone(),
                package_id: p.id.clone(),
                install_source: if store { "store" } else { "winget" }.into(),
                ..Default::default()
            })
            .collect()
    };
    // Whatever winget does not know has to be installed by hand.
    let mut manual: Vec<App> = unavailable
        .iter()
        .map(|name| {
            let program = known.get(&name.to_lowercase());
            App {
                name: name.clone(),
                version: program.map(|p| p.version.clone()).unwrap_or_default(),
                publisher: program.map(|p| p.publisher.clone()).unwrap_or_default(),
                install_source: "manual".into(),
                ..Default::default()
            }
        })
        .collect();
    manual.sort_by_key(|a| a.name.to_lowercase());
    manual.dedup_by_key(|a| a.name.to_lowercase());
    Inventory {
        captured_at: Utc::now(),
        winget: packages(false),
        store: packages(true),
        scoop: Vec::new(),
        choco: Vec::new(),
        manual,
    }
}

/// Scoop and Chocolatey keep one folder per app, so the names of the folders
/// are the list.
fn folder_names(dir: impl AsRef<Path>, source: &str) -> Vec<App> {
    let mut out: Vec<App> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != "scoop")
        .map(|name| App {
            package_id: name.clone(),
            name,
            install_source: source.into(),
            ..Default::default()
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The Markdown list you keep next to you while setting up the new PC.
fn checklist(inv: &Inventory) -> String {
    let mut out = String::from("# Apps to install yourself\n\n");
    // Names come from the registry; a line break would spoil the list.
    let clean = |s: &str| s.replace(['\r', '\n'], " ").trim().to_string();
    if inv.manual.is_empty() {
        out.push_str("Nothing: winget can reinstall every app it found.\n");
    } else {
        out.push_str("winget cannot reinstall these.\n\n");
        for app in &inv.manual {
            let _ = write!(out, "- [ ] {}", clean(&app.name));
            if !app.version.is_empty() {
                let _ = write!(out, " {}", clean(&app.version));
            }
            if !app.publisher.is_empty() {
                let _ = write!(out, " ({})", clean(&app.publisher));
            }
            out.push('\n');
        }
    }
    for (title, command, apps) in [
        ("Scoop", "scoop install", &inv.scoop),
        ("Chocolatey", "choco install", &inv.choco),
    ] {
        if !apps.is_empty() {
            let names: Vec<_> = apps.iter().map(|a| a.name.as_str()).collect();
            let _ = write!(
                out,
                "\n## {title}\n\n```\n{command} {}\n```\n",
                names.join(" ")
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPORT: &str = r#"{"Sources":[
        {"Packages":[{"PackageIdentifier":"Git.Git","Version":"2.5"}],"SourceDetails":{"Name":"winget"}},
        {"Packages":[{"PackageIdentifier":"9NKSQGP7F2NH"}],"SourceDetails":{"Name":"msstore"}}]}"#;

    #[test]
    fn sorts_apps_by_how_they_can_be_reinstalled() {
        let export: Export = serde_json::from_str(EXPORT).unwrap();
        let missing = unavailable(
            "\r   - \r   \\ \rInstalled package is not available from any source: Vendor: Tool\r\nPaket ist in keiner Quelle verfügbar: Mail\r\n",
        );
        assert_eq!(missing, ["Vendor: Tool", "Mail"]);
        let programs = [Program {
            name: "mail".into(),
            version: "3".into(),
            publisher: "Example".into(),
        }];
        let inv = build_inventory(&export, &missing, &programs);
        assert_eq!(inv.winget[0].package_id, "Git.Git");
        assert_eq!(inv.store.len(), 1);
        assert_eq!(inv.manual[0].publisher, "Example");
        let text = checklist(&inv);
        assert!(text.contains("- [ ] Mail 3 (Example)"), "{text}");
    }

    #[test]
    fn reads_v01_inventory_with_nulls() {
        let inv: Inventory = serde_json::from_str(
            r#"{"captured_at":"2025-01-02T03:04:05Z","winget":null,"store":null,"scoop":null,"choco":null,"manual":[{"name":"X","install_source":"manual","reason":"y"}],"bucket_counts":{}}"#,
        )
        .unwrap();
        assert_eq!(inv.manual.len(), 1);
    }

    #[test]
    fn hides_progress_noise() {
        assert_eq!(readable("  ██████▒▒▒  10 MB / 20 MB"), None);
        assert_eq!(readable("   - "), None);
        assert_eq!(
            readable("\r - \rInstalling Git").as_deref(),
            Some("Installing Git")
        );
    }
}
