//! A sandbox with made-up data. It uses the real engine, the real restic and
//! the real files module, but never reads your profile or the registry.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde_json::json;

use crate::config::{Config, Profile};
use crate::engine::{Engine, ModulePreview, SecretDir, Sink};
use crate::manifest::ModuleStatus;
use crate::modules::{Captured, Module, Restored, files::Files, wifi};
use crate::restic::Restic;
use crate::{paths, util};

/// Published on purpose: it only ever protects made-up data.
pub const PASSPHRASE: &str = "ditch-demo-only";
/// The modules of the demo, in display order.
pub const MODULES: [&str; 6] = ["apps", "default-apps", "wifi", "fonts", "theme", "files"];

/// The made-up home folder, as path and contents.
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
            Box::new(APPS),
            Box::new(DEFAULT_APPS),
            Box::new(DemoWifi),
            Box::new(FONTS),
            Box::new(THEME),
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

/// A folder chosen with `DITCH_DEMO_DIR`, which is kept after the demo.
pub fn base_dir() -> Option<PathBuf> {
    paths::env_path("DITCH_DEMO_DIR")
}

/// Notes that a restore got this far, in place of changing the PC.
fn marker(e: &Engine, name: &str, value: &serde_json::Value) -> Result<Restored> {
    util::write_json(&e.home.join(".ditch-demo").join(name), value)?;
    Ok(Restored {
        notes: vec!["demo only, nothing on this PC was changed".into()],
        ..Default::default()
    })
}

/// A made-up item. It is really saved and read back, but never applied.
struct Sample {
    /// Name of the module it stands in for.
    name: &'static str,
    /// The made-up data that is written to the backup.
    saved: &'static [&'static str],
    /// Summary shown after a backup.
    captured: &'static str,
    /// Summary shown before a restore.
    preview: &'static str,
    /// What a real restore would have done.
    left_out: &'static str,
}

/// Stands in for the winget module.
const APPS: Sample = Sample {
    name: "apps",
    saved: &[
        "Git.Git",
        "Microsoft.VisualStudioCode",
        "Mozilla.Firefox",
        "VideoLAN.VLC",
    ],
    captured: "4 sample apps",
    preview: "4 sample apps to install with winget",
    left_out: "winget was not run",
};

/// Stands in for the default apps module.
const DEFAULT_APPS: Sample = Sample {
    name: "default-apps",
    saved: &[".html: Firefox", ".mp4: VLC", ".txt: Visual Studio Code"],
    captured: "3 sample choices saved as a checklist",
    preview: "checklist of 3 sample choices",
    left_out: "no checklist was written",
};

/// Stands in for the fonts module.
const FONTS: Sample = Sample {
    name: "fonts",
    saved: &["Demo Sans", "Demo Mono"],
    captured: "2 sample fonts",
    preview: "2 sample fonts",
    left_out: "no font was installed",
};

/// Stands in for the theme module.
const THEME: Sample = Sample {
    name: "theme",
    saved: &["dark mode", "accent #0A84FF"],
    captured: "dark mode, accent #0A84FF",
    preview: "dark mode, accent #0A84FF",
    left_out: "the registry was not changed",
};

impl Sample {
    /// Fails unless the data came back exactly as it was saved.
    fn check(&self, dir: &Path) -> Result<()> {
        let saved: Vec<String> = util::read_json(&dir.join("sample.json"))?;
        if saved != self.saved {
            bail!("the sample data is damaged");
        }
        Ok(())
    }
}

impl Module for Sample {
    fn name(&self) -> &'static str {
        self.name
    }

    fn backup(&self, _: &Engine, _: &str, dir: &Path) -> Result<Captured> {
        util::write_json(&dir.join("sample.json"), &self.saved)?;
        Ok(Captured {
            items: self.saved.len(),
            details: self.captured.into(),
            ..Default::default()
        })
    }

    fn preview(&self, _: &Engine, dir: &Path, _: &ModuleStatus) -> Result<ModulePreview> {
        self.check(dir)?;
        Ok(ModulePreview {
            details: self.preview.into(),
            ..Default::default()
        })
    }

    fn restore(&self, e: &Engine, dir: &Path, _: &ModuleStatus) -> Result<Restored> {
        self.check(dir)?;
        marker(
            e,
            &format!("{}-restored.json", self.name),
            &json!({ "note": self.left_out }),
        )
    }
}

/// Two made-up networks. They take the same path through the encrypted
/// repository as real ones; only `netsh` is left out.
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

    fn preview(&self, e: &Engine, dir: &Path, status: &ModuleStatus) -> Result<ModulePreview> {
        wifi::preview(e, dir, status)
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
