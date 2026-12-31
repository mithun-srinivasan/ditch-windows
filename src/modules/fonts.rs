//! Fonts you added, for yourself or for everyone on the PC.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Captured, Module, Restored};
use crate::engine::{Engine, ModulePreview};
use crate::manifest::ModuleStatus;
use crate::platform::{self, Scope};
use crate::restore_files::{Stats, copy_file, place};
use crate::util::{self, count, null_default};

/// The `fonts` module.
pub struct Fonts;

/// Contents of `fonts.json`.
#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    /// When the fonts were saved.
    captured_at: DateTime<Utc>,
    /// One entry for each font.
    #[serde(default, deserialize_with = "null_default")]
    fonts: Vec<SavedFont>,
}

/// One font and where its file is.
#[derive(Debug, Serialize, Deserialize)]
struct SavedFont {
    /// Name in the registry, such as `Inter Bold (TrueType)`.
    display_name: String,
    /// Name of the original file.
    file_name: String,
    /// Path inside the backup.
    backup_file: String,
    /// Whether it was installed for one user or for everyone.
    scope: Scope,
}

impl Module for Fonts {
    fn name(&self) -> &'static str {
        "fonts"
    }

    /// Copies every font that did not come with Windows. Bitmap fonts (`.fon`)
    /// are skipped.
    fn backup(&self, _: &Engine, _id: &str, dir: &Path) -> Result<Captured> {
        let mut captured = Captured::default();
        let mut fonts = Vec::new();
        let mut seen = BTreeSet::new();
        for scope in [Scope::User, Scope::System] {
            for font in platform::fonts(scope)? {
                let bitmap = font
                    .path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("fon"));
                // Skip bitmap fonts, missing files, fonts of Windows, and
                // doubles.
                if bitmap
                    || !font.path.is_file()
                    || (scope == Scope::System && platform::ships_with_windows(&font.path))
                    || !seen.insert((scope as u8, font.display_name.to_lowercase()))
                {
                    continue;
                }
                let file_name = font
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                // Numbered, because two fonts can have the same file name.
                let backup_file = format!("files/{:04}-{file_name}", fonts.len());
                if let Err(e) = copy_file(&font.path, &dir.join(&backup_file)) {
                    captured
                        .warnings
                        .push(format!("{}: {e:#}", font.display_name));
                    continue;
                }
                fonts.push(SavedFont {
                    display_name: font.display_name,
                    file_name,
                    backup_file,
                    scope,
                });
            }
        }
        captured.items = fonts.len();
        captured.details = count(fonts.len(), "font");
        util::write_json(
            &dir.join("fonts.json"),
            &Saved {
                captured_at: Utc::now(),
                fonts,
            },
        )?;
        Ok(captured)
    }

    /// Counts the fonts and those already here.
    fn preview(&self, _: &Engine, dir: &Path, _: &ModuleStatus) -> Result<ModulePreview> {
        let saved = load(dir)?;
        let mut p = ModulePreview {
            details: count(saved.len(), "font"),
            ..Default::default()
        };
        for font in &saved {
            p.files += 1;
            p.bytes += util::safe_join(dir, &font.backup_file)?.metadata()?.len();
            if target(font).is_ok_and(|(path, _)| path.exists()) {
                p.existing += 1;
            }
        }
        if cfg!(windows)
            && !platform::is_elevated()
            && saved.iter().any(|f| f.scope == Scope::System)
        {
            p.notes.push(
                "Installed for you only; run as administrator to install for everyone".into(),
            );
        }
        Ok(p)
    }

    /// Copies each font to the font folder and registers it.
    fn restore(&self, e: &Engine, dir: &Path, _: &ModuleStatus) -> Result<Restored> {
        let mut result = Restored::default();
        let mut stats = Stats::default();
        let mut policy = e.policy();
        for font in &load(dir)? {
            let mut install = || -> Result<()> {
                let (path, scope) = target(font)?;
                let skipped = stats.skipped;
                place(
                    &util::safe_join(dir, &font.backup_file)?,
                    &path,
                    &mut policy,
                    &mut stats,
                )?;
                // Do not register a file the user chose to keep out.
                if stats.skipped == skipped {
                    platform::register_font(&font.display_name, &path, scope)?;
                }
                Ok(())
            };
            if let Err(e) = install() {
                result
                    .warnings
                    .push(format!("{}: {e:#}", font.display_name));
            }
        }
        platform::announce_fonts();
        result.notes.push(format!(
            "{} installed, {} already there, {} skipped",
            count(stats.restored, "font"),
            stats.unchanged,
            stats.skipped
        ));
        Ok(result)
    }
}

/// Reads the saved list and confirms every font file is present.
fn load(dir: &Path) -> Result<Vec<SavedFont>> {
    let saved: Saved = util::read_json(&dir.join("fonts.json"))?;
    for font in &saved.fonts {
        if !util::safe_join(dir, &font.backup_file)?.is_file() {
            bail!("{} is missing from the backup", font.display_name);
        }
    }
    Ok(saved.fonts)
}

/// Where a font goes. Without administrator rights, everything is per user.
fn target(font: &SavedFont) -> Result<(PathBuf, Scope)> {
    let scope = if font.scope == Scope::System && platform::is_elevated() {
        Scope::System
    } else {
        Scope::User
    };
    let dir = platform::font_dir(scope).context("find the font folder")?;
    if font.file_name.contains(['/', '\\']) {
        bail!("unsafe font file name");
    }
    Ok((util::safe_join(&dir, &font.file_name)?, scope))
}
