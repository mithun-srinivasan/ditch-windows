//! A sandbox with made-up data. It uses the real engine, the real restic and
//! the real files module, but never reads your profile or the registry.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::json;

use crate::config::{Config, Profile};
use crate::engine::{Engine, ModulePreview, SecretDir, Sink};
use crate::manifest::ModuleStatus;
use crate::modules::{Captured, Module, Restored, files::Files, wifi};
use crate::restic::Restic;
use crate::{paths, util};

/// Published on purpose: it only ever protects made-up data.
pub const PASSPHRASE: &str = "ditch-demo-only";
pub const MODULES: [&str; 4] = ["apps", "wifi", "theme", "files"];

const HOME: [(&str, &str); 7] = [
    (
        "Documents/welcome.txt",
        "Welcome to the ditch-windows demo.\nThis file is made up.\n",
    ),
    (
        "Documents/notes/todo.md",
        "# Moving day\n\n- [x] Pack up the old PC\n- [ ] Preview the restore\n",
    ),
    (
        "Desktop/readme.txt",
        "Pretend this is a note on your desktop.\n",
    ),
    ("Pictures/photo-notes.txt", "No real photos here.\n"),
    ("Downloads/sample-download.txt", "A sample download.\n"),
    (
        "Documents/node_modules/ignored.txt",
        "Left out by the profile.\n",
    ),
    ("Documents/scratch.tmp", "Left out too.\n"),
];

/// Builds a demo engine that lives entirely under `base`.
pub fn engine(base: &Path, binary: PathBuf, sink: Sink) -> Result<Engine> {
    let home = base.join("home");
    for (name, text) in HOME {
        let path = home.join(name);
        if !path.exists() {
            fs::create_dir_all(path.parent().unwrap_or(&home))?;
            fs::write(path, text)?;
        }
    }
    let defaults = Config::default();
    let profile = Profile {
        enabled_modules: MODULES.map(String::from).to_vec(),
        ..defaults.profiles[&defaults.default_profile].clone()
    };
    let repo = base.join("repo").to_string_lossy().into_owned();
    Ok(Engine {
        restic: Restic::new(repo.clone(), PASSPHRASE.into(), binary),
        config: Config {
            repo_url: repo,
            ..defaults
        },
        profile,
        home,
        real_home: false,
        modules: vec![
            Box::new(DemoApps),
            Box::new(DemoWifi),
            Box::new(DemoTheme),
            Box::new(Files),
        ],
        sink,
        ask: None,
        data_dir: base.join("state"),
    })
}

/// Changes a file after the backup so the preview has something to show.
pub fn simulate_edit(home: &Path) -> Result<()> {
    fs::write(
        home.join("Documents/welcome.txt"),
        "Edited after the backup.\nA restore keeps this version as a .bak file.\n",
    )?;
    fs::remove_file(home.join("Desktop/readme.txt")).or_else(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(e),
    })?;
    Ok(())
}

pub fn base_dir() -> Option<PathBuf> {
    paths::env_path("DITCH_DEMO_DIR")
}

fn marker(e: &Engine, name: &str, value: &serde_json::Value) -> Result<Restored> {
    util::write_json(&e.home.join(".ditch-demo").join(name), value)?;
    Ok(Restored {
        notes: vec!["demo only, nothing on this PC was changed".into()],
        ..Default::default()
    })
}

struct DemoApps;

impl Module for DemoApps {
    fn name(&self) -> &'static str {
        "apps"
    }

    fn backup(&self, _: &Engine, _: &str, dir: &Path) -> Result<Captured> {
        let apps = [
            "Git.Git",
            "Microsoft.VisualStudioCode",
            "Mozilla.Firefox",
            "VideoLAN.VLC",
        ];
        util::write_json(&dir.join("apps.json"), &json!({ "apps": apps }))?;
        Ok(Captured {
            items: apps.len(),
            details: "4 sample apps".into(),
            ..Default::default()
        })
    }

    fn preview(&self, _: &Engine, dir: &Path, _: &ModuleStatus) -> Result<ModulePreview> {
        let saved: serde_json::Value = util::read_json(&dir.join("apps.json"))?;
        let n = saved["apps"].as_array().map_or(0, Vec::len);
        Ok(ModulePreview {
            details: format!("{} to install with winget", util::count(n, "sample app")),
            ..Default::default()
        })
    }

    fn restore(&self, e: &Engine, _: &Path, _: &ModuleStatus) -> Result<Restored> {
        marker(
            e,
            "apps-restored.json",
            &json!({ "note": "winget was not run" }),
        )
    }
}

struct DemoTheme;

impl Module for DemoTheme {
    fn name(&self) -> &'static str {
        "theme"
    }

    fn backup(&self, _: &Engine, _: &str, dir: &Path) -> Result<Captured> {
        util::write_json(
            &dir.join("theme.json"),
            &json!({ "accent_color": "#0A84FF", "dark_mode": true }),
        )?;
        Ok(Captured {
            items: 1,
            details: "dark mode, accent #0A84FF".into(),
            ..Default::default()
        })
    }

    fn preview(&self, _: &Engine, dir: &Path, _: &ModuleStatus) -> Result<ModulePreview> {
        let saved: serde_json::Value = util::read_json(&dir.join("theme.json"))?;
        Ok(ModulePreview {
            details: format!(
                "dark mode, accent {}",
                saved["accent_color"].as_str().unwrap_or("unknown")
            ),
            ..Default::default()
        })
    }

    fn restore(&self, e: &Engine, _: &Path, _: &ModuleStatus) -> Result<Restored> {
        marker(
            e,
            "theme-restored.json",
            &json!({ "note": "the registry was not changed" }),
        )
    }
}

struct DemoWifi;

impl Module for DemoWifi {
    fn name(&self) -> &'static str {
        "wifi"
    }

    fn backup(&self, e: &Engine, id: &str, dir: &Path) -> Result<Captured> {
        let secret = SecretDir::new(e)?;
        for name in ["Demo Home", "Demo Cafe"] {
            fs::write(
                secret.path().join(format!("{name}.xml")),
                format!(
                    "<?xml version=\"1.0\"?><WLANProfile><name>{name}</name><keyMaterial>not-a-real-password</keyMaterial><protected>false</protected></WLANProfile>"
                ),
            )?;
        }
        wifi::store(e, id, dir, &secret)
    }

    fn preview(&self, _: &Engine, dir: &Path, status: &ModuleStatus) -> Result<ModulePreview> {
        wifi::preview(dir, status)
    }

    fn restore(&self, e: &Engine, _: &Path, status: &ModuleStatus) -> Result<Restored> {
        let n = wifi::fetch(e, status)?.map_or(0, |(_, files)| files.len());
        marker(
            e,
            "wifi-restored.json",
            &json!({ "networks": n, "note": "netsh was not run" }),
        )
    }
}
