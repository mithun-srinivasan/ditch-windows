//! The Linux half of [`super`]: puts back what was saved on Windows, using the
//! tools of the desktop. Reading a Linux system is not supported.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use super::{Font, Program, Scope, Theme};
use crate::{paths, proc};

/// Always false. Everything is restored for the current user.
pub fn is_elevated() -> bool {
    false
}

/// Always 0.
pub fn windows_build() -> u32 {
    0
}

/// Always empty.
pub fn installed_programs() -> Vec<Program> {
    Vec::new()
}

/// The language of the system, such as `de_DE.UTF-8`.
pub fn locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default()
}

/// A personal folder such as Documents, which many systems translate:
/// `~/Dokumente` in German, for example.
pub fn known_folder(name: &str) -> Option<PathBuf> {
    let home = paths::home_dir().ok()?;
    let config = paths::env_path("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    let text = std::fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
    user_dir(&text, name, &home)
}

/// Finds a folder in the contents of `user-dirs.dirs`.
fn user_dir(text: &str, name: &str, home: &Path) -> Option<PathBuf> {
    let key = match name.to_ascii_lowercase().as_str() {
        "downloads" => "XDG_DOWNLOAD_DIR".to_string(),
        other => format!("XDG_{}_DIR", other.to_ascii_uppercase()),
    };
    let value = text
        .lines()
        .find_map(|line| line.trim().strip_prefix(&key)?.strip_prefix('='))?
        .trim_matches('"');
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    };
    // A folder that was turned off points at the home folder itself.
    (path.is_absolute() && path != home).then_some(path)
}

/// Where the current user's fonts go. There is no shared folder to write to.
pub fn font_dir(scope: Scope) -> Option<PathBuf> {
    if scope == Scope::System {
        return None;
    }
    let data = paths::env_path("XDG_DATA_HOME")
        .or_else(|| Some(paths::home_dir().ok()?.join(".local/share")))?;
    Some(data.join("fonts"))
}

/// Always an error.
pub fn fonts(_: Scope) -> Result<Vec<Font>> {
    bail!("fonts can only be saved on Windows")
}

/// Always false.
pub fn ships_with_windows(_: &Path) -> bool {
    false
}

/// Nothing to do: a font is installed once its file is in the font folder.
pub fn register_font(_: &str, _: &Path, _: Scope) -> Result<()> {
    Ok(())
}

/// Makes new fonts show up. Programs find them later if this fails.
pub fn announce_fonts() {
    let _ = proc::run(Command::new("fc-cache").arg("-f"), |_| false);
}

/// Always an error.
pub fn read_theme() -> Result<Theme> {
    bail!("the theme can only be saved on Windows")
}

/// Sets the wallpaper, dark or light mode and the accent color. Returns what
/// this desktop, or its version, could not take over.
pub fn apply_theme(theme: &Theme) -> Result<Vec<&'static str>> {
    /// How the two settings that not every desktop has are called.
    const MODE: &str = "dark or light mode";
    /// See above.
    const ACCENT: &str = "accent color";
    let mut left = Vec::new();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    let is = |names: &[&str]| names.iter().any(|n| desktop.contains(n));
    let light = theme.apps_use_light_theme.map(|v| v != 0);
    if is(&["kde"]) {
        if let Some(light) = light {
            let scheme = if light { "BreezeLight" } else { "BreezeDark" };
            if run("plasma-apply-colorscheme", &[scheme]).is_err() {
                left.push(MODE);
            }
        }
        if let Some(accent) = theme.accent_hex() {
            // Plasma before 5.25 has no accent color.
            if run("plasma-apply-colorscheme", &["--accent-color", &accent]).is_err() {
                left.push(ACCENT);
            }
        }
        if !theme.wallpaper.is_empty() {
            run("plasma-apply-wallpaperimage", &[&theme.wallpaper])?;
        }
        return Ok(left);
    }
    if is(&["gnome", "unity", "budgie"]) {
        let interface = "org.gnome.desktop.interface";
        if let Some(light) = light {
            let scheme = if light { "default" } else { "prefer-dark" };
            // GNOME before 42 has no such setting.
            if run("gsettings", &["set", interface, "color-scheme", scheme]).is_err() {
                left.push(MODE);
            }
        }
        if let Some(name) = theme.accent_hex().as_deref().and_then(nearest_accent) {
            // GNOME before 47 has no accent color.
            if run("gsettings", &["set", interface, "accent-color", name]).is_err() {
                left.push(ACCENT);
            }
        }
        if !theme.wallpaper.is_empty() {
            let uri = file_uri(&theme.wallpaper);
            let background = "org.gnome.desktop.background";
            run("gsettings", &["set", background, "picture-uri", &uri])?;
            // GNOME before 42 has no separate picture for dark mode.
            let _ = run("gsettings", &["set", background, "picture-uri-dark", &uri]);
        }
        return Ok(left);
    }
    if is(&["cinnamon"]) {
        if !theme.wallpaper.is_empty() {
            let uri = file_uri(&theme.wallpaper);
            let background = "org.cinnamon.desktop.background";
            run("gsettings", &["set", background, "picture-uri", &uri])?;
        }
        // Its modes and accents are themes, which differ between versions.
        left.extend(light.map(|_| MODE));
        left.extend(theme.accent_hex().map(|_| ACCENT));
        return Ok(left);
    }
    if theme.wallpaper.is_empty() {
        bail!("only GNOME, KDE Plasma and Cinnamon can be set up automatically");
    }
    bail!(
        "only GNOME, KDE Plasma and Cinnamon can be set up automatically; your wallpaper is {}",
        theme.wallpaper
    )
}

/// Runs a desktop tool and turns a failure into an error.
fn run(program: &str, args: &[&str]) -> Result<()> {
    let out = proc::run(Command::new(program).args(args), |_| true)
        .with_context(|| format!("{program} is needed to change the theme"))?;
    if !out.ok() {
        bail!("{program}: {}", out.message());
    }
    Ok(())
}

/// A path as a `file://` address, with special characters escaped.
fn file_uri(path: &str) -> String {
    let mut out = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The GNOME accent that looks most like a `#RRGGBB` color.
fn nearest_accent(hex: &str) -> Option<&'static str> {
    const ACCENTS: [(&str, [i32; 3]); 9] = [
        ("blue", [0x35, 0x84, 0xe4]),
        ("teal", [0x21, 0x90, 0xa4]),
        ("green", [0x3a, 0x94, 0x4a]),
        ("yellow", [0xc8, 0x88, 0x00]),
        ("orange", [0xed, 0x5b, 0x00]),
        ("red", [0xe6, 0x2d, 0x42]),
        ("pink", [0xd5, 0x61, 0x99]),
        ("purple", [0x91, 0x41, 0xac]),
        ("slate", [0x6f, 0x83, 0x96]),
    ];
    let bytes = crate::util::unhex(hex.strip_prefix('#')?)?;
    let distance = |color: &[i32; 3]| -> i32 {
        color
            .iter()
            .zip(&bytes)
            .map(|(a, b)| (a - i32::from(*b)).pow(2))
            .sum()
    };
    ACCENTS
        .iter()
        .min_by_key(|(_, color)| distance(color))
        .map(|(name, _)| *name)
}

/// Always empty.
pub fn default_apps() -> Vec<(String, String)> {
    Vec::new()
}

/// Always `None`.
pub fn program_name(_: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_translated_folders() {
        let text = "# comment\nXDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\nXDG_DOWNLOAD_DIR=\"/data/dl\"\nXDG_MUSIC_DIR=\"$HOME/\"\n";
        let find = |name| user_dir(text, name, Path::new("/home/me"));
        assert_eq!(find("Documents"), Some("/home/me/Dokumente".into()));
        assert_eq!(find("Downloads"), Some("/data/dl".into()));
        assert_eq!(find("Music"), None, "turned off");
        assert_eq!(find("source"), None);
    }

    #[test]
    fn describes_the_theme_for_gnome() {
        assert_eq!(file_uri("/a b/ü.jpg"), "file:///a%20b/%C3%BC.jpg");
        assert_eq!(nearest_accent("#0078D4"), Some("blue"));
        assert_eq!(nearest_accent("#117733"), Some("green"));
        assert_eq!(nearest_accent("blue"), None);
    }
}
