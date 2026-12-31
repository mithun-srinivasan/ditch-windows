//! The things ditch-windows can pack up. Each module wraps one Windows area.

pub mod apps;
pub mod default_apps;
pub mod files;
pub mod flatpak;
pub mod fonts;
pub mod theme;
pub mod wifi;

use std::path::Path;

use anyhow::Result;

use crate::engine::{Engine, ModulePreview};
use crate::lang::n;
use crate::manifest::ModuleStatus;

/// Names as stored in configs and backups, in display order.
pub const MODULE_NAMES: [&str; 6] = ["winget", "default-apps", "wifi", "fonts", "theme", "files"];

/// What a module saved.
#[derive(Debug, Default)]
pub struct Captured {
    /// How many things were saved.
    pub items: usize,
    /// One line for people, such as `12 fonts`.
    pub details: String,
    /// Things you asked for that were not fully saved.
    pub warnings: Vec<String>,
    /// Extra repository snapshots owned by the module.
    pub snapshots: Vec<String>,
}

/// What a module did during a restore.
#[derive(Debug, Default)]
pub struct Restored {
    /// What to tell the user.
    pub notes: Vec<String>,
    /// Things that were selected but not restored.
    pub warnings: Vec<String>,
}

/// One thing that can be packed up and put back.
///
/// The engine calls `backup` when saving, `preview` before every restore and
/// during `verify`, and `restore` only after the user agreed. To add a module,
/// see `docs/DEVELOPMENT.md`.
pub trait Module: Send {
    /// The name stored in configs and backups. It must never change.
    fn name(&self) -> &'static str;
    /// Writes non-secret data into `dir`. Large or secret data goes straight
    /// into the encrypted repository instead.
    fn backup(&self, e: &Engine, id: &str, dir: &Path) -> Result<Captured>;
    /// Reads the saved data back and describes a restore. Must not write, and
    /// must fail when the saved data is unusable, because `verify` relies on it.
    fn preview(&self, e: &Engine, dir: &Path, status: &ModuleStatus) -> Result<ModulePreview>;
    /// Puts the saved data back on this PC.
    fn restore(&self, e: &Engine, dir: &Path, status: &ModuleStatus) -> Result<Restored>;
}

/// Every module of the real program, in the order they run.
pub fn all() -> Vec<Box<dyn Module>> {
    vec![
        Box::new(apps::Apps),
        Box::new(default_apps::DefaultApps),
        Box::new(wifi::Wifi),
        Box::new(fonts::Fonts),
        Box::new(theme::ThemeModule),
        Box::new(files::Files),
    ]
}

/// The modules that can save something on this system. Linux is where people
/// arrive, so there only files can be backed up.
pub fn savable() -> &'static [&'static str] {
    if cfg!(windows) {
        &MODULE_NAMES
    } else {
        &["files"]
    }
}

/// Name and one-line description for menus.
pub fn describe(name: &str) -> (&'static str, &'static str) {
    match name {
        "winget" => (n("Apps"), n("Installed programs, reinstalled with winget")),
        "apps" => (n("Apps"), n("Sample app list")),
        "default-apps" => (n("Default apps"), n("Which app opens which link or file")),
        "wifi" => (n("Wi-Fi"), n("Saved networks and their passwords")),
        "fonts" => (n("Fonts"), n("Fonts you added to Windows")),
        "theme" => (n("Theme"), n("Wallpaper, accent color, light or dark mode")),
        "files" => (n("Files"), n("The folders in your profile")),
        _ => (n("Unknown"), n("Made by a different version")),
    }
}
