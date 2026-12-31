//! Wallpaper, accent color, and light or dark mode.

use std::path::Path;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Captured, Module, Restored};
use crate::engine::{Engine, ModulePreview};
use crate::manifest::ModuleStatus;
use crate::platform::{self, Theme};
use crate::restore_files::copy_file;
use crate::{paths, util};

/// The `theme` module.
pub struct ThemeModule;

/// Contents of `theme.json`.
#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    /// When the theme was read.
    captured_at: DateTime<Utc>,
    /// The registry values.
    theme: Theme,
    /// The wallpaper's path inside the backup. Empty when there is none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    wallpaper_file: String,
}

impl Module for ThemeModule {
    fn name(&self) -> &'static str {
        "theme"
    }

    /// Reads the values and copies the wallpaper. A wallpaper that cannot be
    /// read is a warning, not a failure.
    fn backup(&self, _: &Engine, _id: &str, dir: &Path) -> Result<Captured> {
        let theme = platform::read_theme()?;
        let mut captured = Captured {
            items: 1,
            details: describe(&theme),
            ..Default::default()
        };
        let mut wallpaper_file = String::new();
        if !theme.wallpaper.is_empty() {
            let source = Path::new(&theme.wallpaper);
            let rel = format!("assets/wallpaper{}", extension(source));
            match copy_file(source, &dir.join(&rel)) {
                Ok(()) => {
                    wallpaper_file = rel;
                    captured.items += 1;
                }
                Err(e) => captured
                    .warnings
                    .push(format!("wallpaper not saved: {e:#}")),
            }
        }
        util::write_json(
            &dir.join("theme.json"),
            &Saved {
                captured_at: Utc::now(),
                theme,
                wallpaper_file,
            },
        )?;
        Ok(captured)
    }

    /// Describes the theme and checks that the wallpaper is there.
    fn preview(&self, _: &Engine, dir: &Path, _: &ModuleStatus) -> Result<ModulePreview> {
        let saved: Saved = util::read_json(&dir.join("theme.json"))?;
        if !saved.wallpaper_file.is_empty()
            && !util::safe_join(dir, &saved.wallpaper_file)?.is_file()
        {
            bail!("the wallpaper is missing from the backup");
        }
        Ok(ModulePreview {
            details: describe(&saved.theme),
            ..Default::default()
        })
    }

    /// Gives the wallpaper a permanent home, then applies the values.
    fn restore(&self, _: &Engine, dir: &Path, _: &ModuleStatus) -> Result<Restored> {
        let saved: Saved = util::read_json(&dir.join("theme.json"))?;
        let mut theme = saved.theme;
        theme.wallpaper = if saved.wallpaper_file.is_empty() {
            String::new()
        } else {
            // Windows keeps using this path, so it needs a permanent home.
            let source = util::safe_join(dir, &saved.wallpaper_file)?;
            let target = paths::restored_dir().join(format!("wallpaper{}", extension(&source)));
            copy_file(&source, &target)?;
            target.to_string_lossy().into_owned()
        };
        let left = platform::apply_theme(&theme)?;
        let mut notes = vec![format!(
            "Applied {}. Sign out and back in if some colors look old",
            describe(&theme)
        )];
        if !left.is_empty() {
            notes = vec![format!(
                "Your desktop could not take over the {}. Set it in your desktop's settings; it was: {}",
                left.join(" and the "),
                describe(&theme)
            )];
        }
        Ok(Restored {
            notes,
            ..Default::default()
        })
    }
}

/// The theme in a few words, such as `dark mode, accent #0078D4`.
fn describe(theme: &Theme) -> String {
    let mut parts = vec![
        if theme.is_dark() {
            "dark mode"
        } else {
            "light mode"
        }
        .to_string(),
    ];
    if let Some(accent) = theme.accent_hex() {
        parts.push(format!("accent {accent}"));
    }
    if !theme.wallpaper.is_empty() {
        parts.push("wallpaper".into());
    }
    parts.join(", ")
}

/// `.jpg` and the like; empty for Windows' extensionless cached wallpaper.
fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|e| format!(".{}", e.to_lowercase()))
        .unwrap_or_default()
}
