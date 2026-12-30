//! The things ditch-windows can pack up. Each module wraps one Windows area.

pub mod apps;
pub mod default_apps;
pub mod files;
pub mod fonts;
pub mod theme;
pub mod wifi;

use std::path::Path;

use anyhow::Result;

use crate::engine::{Engine, ModulePreview};
use crate::manifest::ModuleStatus;

/// Names as stored in configs and backups, in display order.
pub const MODULE_NAMES: [&str; 6] = ["winget", "default-apps", "wifi", "fonts", "theme", "files"];

/// What a module saved.
#[derive(Debug, Default)]
pub struct Captured {
    pub items: usize,
    pub details: String,
    /// Things you asked for that were not fully saved.
    pub warnings: Vec<String>,
    /// Extra repository snapshots owned by the module.
    pub snapshots: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Restored {
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

pub trait Module: Send {
    fn name(&self) -> &'static str;
    /// Writes non-secret data into `dir`. Large or secret data goes straight
    /// into the encrypted repository instead.
    fn backup(&self, e: &Engine, id: &str, dir: &Path) -> Result<Captured>;
    /// Reads the saved data back and describes a restore. Must not write, and
    /// must fail when the saved data is unusable, because `verify` relies on it.
    fn preview(&self, e: &Engine, dir: &Path, status: &ModuleStatus) -> Result<ModulePreview>;
    fn restore(&self, e: &Engine, dir: &Path, status: &ModuleStatus) -> Result<Restored>;
}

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

/// Name and one-line description for menus.
pub fn describe(name: &str) -> (&'static str, &'static str) {
    match name {
        "winget" => ("Apps", "Installed programs, reinstalled with winget"),
        "apps" => ("Apps", "Sample app list"),
        "default-apps" => ("Default apps", "Which app opens which link or file"),
        "wifi" => ("Wi-Fi", "Saved networks and their passwords"),
        "fonts" => ("Fonts", "Fonts you added to Windows"),
        "theme" => ("Theme", "Wallpaper, accent color, light or dark mode"),
        "files" => ("Files", "The folders in your profile"),
        _ => ("Unknown", "Made by a different version"),
    }
}
