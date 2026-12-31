//! The small amount of Windows state that ditch-windows reads and writes.
//! Other platforms get stubs so the engine and demo can run in CI.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// An entry from the "Installed apps" registry keys.
#[derive(Debug, Clone, Default)]
pub struct Program {
    /// Name as shown in Settings.
    pub name: String,
    /// Version, or empty.
    pub version: String,
    /// Publisher, or empty.
    pub publisher: String,
}

/// An installed font.
#[derive(Debug, Clone)]
pub struct Font {
    /// Its name in the registry.
    pub display_name: String,
    /// Full path of its file.
    pub path: PathBuf,
    /// Who it is installed for.
    pub scope: Scope,
}

/// Who something is installed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Only the current user. Needs no special rights.
    User,
    /// Everyone on the PC. Needs administrator rights to change.
    System,
}

/// The personalization values we save. Nothing else in the registry is touched.
/// Missing values stay missing instead of turning into zero.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    /// Path of the picture. Empty when there is none.
    pub wallpaper: String,
    /// How it is fitted: fill, fit, stretch, center or span.
    pub wallpaper_style: String,
    /// `1` when the picture is repeated.
    pub tile_wallpaper: String,
    /// 0 for dark apps, 1 for light ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apps_use_light_theme: Option<u32>,
    /// The same for the taskbar and Start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_uses_light_theme: Option<u32>,
    /// Whether surfaces are see-through.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_transparency: Option<u32>,
    /// Accent color on title bars and window borders.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_prevalence: Option<u32>,
    /// Accent color on Start and the taskbar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taskbar_accent: Option<u32>,
    /// The accent color, as 0xAABBGGRR.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent_color: Option<u32>,
    /// The accent color used by Start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_color: Option<u32>,
    /// The accent color used by title bars.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dwm_accent_color: Option<u32>,
    /// An older setting for window borders, as 0xAARRGGBB.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colorization_color: Option<u32>,
    /// The 32-byte accent palette, as hex.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent_palette: Option<String>,
    /// Path of the `.theme` file in use. Saved for reference.
    pub current_theme: String,
}

impl Theme {
    /// True when apps use dark mode.
    pub fn is_dark(&self) -> bool {
        self.apps_use_light_theme == Some(0)
    }

    /// `#RRGGBB`. Windows stores the accent as 0xAABBGGRR.
    pub fn accent_hex(&self) -> Option<String> {
        let c = self.accent_color.filter(|c| *c != 0)?;
        Some(format!(
            "#{:02X}{:02X}{:02X}",
            c & 0xff,
            (c >> 8) & 0xff,
            (c >> 16) & 0xff
        ))
    }
}

/// Name of this PC.
pub fn hostname() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .unwrap_or_else(|| "unknown".into())
}

/// Name of the current account.
pub fn username() -> String {
    ["USERNAME", "USER"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .unwrap_or_else(|| "unknown".into())
}

pub use imp::*;

/// The real thing, on Windows.
#[cfg(windows)]
mod imp {
    use std::collections::BTreeMap;
    use std::ffi::OsStr;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::ptr;

    use anyhow::{Context, Result};
    use windows_sys::Win32::Graphics::Gdi::AddFontResourceW;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    use windows_sys::Win32::UI::Shell::IsUserAnAdmin;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE,
        SPIF_UPDATEINIFILE, SendMessageTimeoutW, SystemParametersInfoW, WM_FONTCHANGE,
        WM_SETTINGCHANGE,
    };
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        REG_BINARY,
    };
    use winreg::{RegKey, RegValue};

    use super::{Font, Program, Scope, Theme};
    use crate::paths::env_path;
    use crate::util;

    /// Registered fonts, for a user or for everyone.
    const FONTS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
    /// Wallpaper settings.
    const DESKTOP: &str = r"Control Panel\Desktop";
    /// Light or dark mode, transparency and the taskbar accent.
    const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    /// Colors of title bars and window borders.
    const DWM: &str = r"Software\Microsoft\Windows\DWM";
    /// The accent color and its palette.
    const ACCENT: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";
    /// The theme in use.
    const THEMES: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes";

    /// Text as UTF-16 with a final NUL, as the Windows API expects.
    fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
        s.as_ref().encode_wide().chain([0]).collect()
    }

    /// The current user's part of the registry.
    fn hkcu() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
    }

    /// The part of the registry shared by everyone.
    fn hklm() -> RegKey {
        RegKey::predef(HKEY_LOCAL_MACHINE)
    }

    /// Whether the program runs as administrator.
    pub fn is_elevated() -> bool {
        // SAFETY: takes no arguments and has no preconditions.
        unsafe { IsUserAnAdmin() != 0 }
    }

    /// The Windows build number, or 0 when it cannot be read.
    pub fn windows_build() -> u32 {
        hklm()
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber"))
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    }

    /// Installed programs by name, without updates and hidden components.
    pub fn installed_programs() -> Vec<Program> {
        /// Where installers list their programs.
        const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
        // 64-bit, 32-bit and per-user programs are listed separately.
        let roots = [
            hklm().open_subkey_with_flags(UNINSTALL, KEY_READ | KEY_WOW64_64KEY),
            hklm().open_subkey_with_flags(UNINSTALL, KEY_READ | KEY_WOW64_32KEY),
            hkcu().open_subkey(UNINSTALL),
        ];
        let mut out = BTreeMap::new();
        for root in roots.into_iter().flatten() {
            for name in root.enum_keys().flatten() {
                let Ok(key) = root.open_subkey(&name) else {
                    continue;
                };
                let text = |v: &str| key.get_value::<String, _>(v).unwrap_or_default();
                let program = Program {
                    name: text("DisplayName").trim().to_string(),
                    version: text("DisplayVersion").trim().to_string(),
                    publisher: text("Publisher").trim().to_string(),
                };
                let hidden = key.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1
                    || !text("ParentKeyName").is_empty()
                    || text("ReleaseType").eq_ignore_ascii_case("Update");
                if !program.name.is_empty() && !hidden {
                    out.entry(program.name.to_lowercase()).or_insert(program);
                }
            }
        }
        out.into_values().collect()
    }

    /// Resolves a home folder that Windows lets you move, for example
    /// Documents redirected into OneDrive or onto another drive.
    pub fn known_folder(name: &str) -> Option<PathBuf> {
        let value = match name.to_ascii_lowercase().as_str() {
            "documents" => "Personal",
            "desktop" => "Desktop",
            "pictures" => "My Pictures",
            "music" => "My Music",
            "videos" => "My Video",
            "downloads" => "{374DE290-123F-4565-9164-39C4925E467B}",
            _ => return None,
        };
        // The names above are Windows' own. Downloads only has an id.
        let raw: String = hkcu()
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders")
            .ok()?
            .get_value(value)
            .ok()?;
        let path = PathBuf::from(expand_env(&raw));
        path.is_absolute().then_some(path)
    }

    /// Replaces `%NAME%` with its value. Unknown names stay as they are.
    fn expand_env(raw: &str) -> String {
        let mut out = String::new();
        let mut rest = raw;
        while let Some(start) = rest.find('%') {
            let Some(len) = rest[start + 1..].find('%') else {
                break;
            };
            let key = &rest[start + 1..start + 1 + len];
            out.push_str(&rest[..start]);
            match std::env::var(key) {
                Ok(value) => out.push_str(&value),
                Err(_) => out.push_str(&rest[start..start + len + 2]),
            }
            rest = &rest[start + len + 2..];
        }
        out + rest
    }

    /// Where fonts are stored.
    pub fn font_dir(scope: Scope) -> Option<PathBuf> {
        match scope {
            Scope::System => Some(env_path("SystemRoot")?.join("Fonts")),
            Scope::User => Some(env_path("LOCALAPPDATA")?.join(r"Microsoft\Windows\Fonts")),
        }
    }

    /// Registered fonts, including ones whose file is missing.
    pub fn fonts(scope: Scope) -> Result<Vec<Font>> {
        let root = match scope {
            Scope::User => hkcu(),
            Scope::System => hklm(),
        };
        let key = match root.open_subkey(FONTS) {
            Ok(key) => key,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).context("read the font list"),
        };
        let dir = font_dir(scope).context("find the font folder")?;
        Ok(key
            .enum_values()
            .flatten()
            .filter_map(|(name, _)| {
                let file: String = key.get_value(&name).ok()?;
                // Joining an absolute path replaces the base, which is intended.
                (!file.trim().is_empty()).then(|| Font {
                    display_name: name,
                    path: dir.join(file),
                    scope,
                })
            })
            .collect())
    }

    /// Files that are part of Windows are hard-linked into the component
    /// store; fonts that were installed later are not.
    pub fn ships_with_windows(path: &Path) -> bool {
        use std::os::windows::io::AsRawHandle;
        let Ok(file) = std::fs::File::open(path) else {
            return false;
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open for the duration of the call and `info`
        // is a valid, writable structure of the expected type.
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle().cast(), &mut info) };
        ok != 0 && info.nNumberOfLinks > 1
    }

    /// Adds a font to the registry and loads it for this session.
    pub fn register_font(display_name: &str, path: &Path, scope: Scope) -> Result<()> {
        // Windows expects a full path for a user's fonts, but only the file
        // name for shared ones.
        let (root, data) = match scope {
            Scope::User => (hkcu(), path.to_string_lossy().into_owned()),
            Scope::System => (
                hklm(),
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            ),
        };
        let (key, _) = root.create_subkey(FONTS).context("open the font list")?;
        key.set_value(display_name, &data)
            .with_context(|| format!("register {display_name}"))?;
        let path = wide(path);
        // SAFETY: `path` is a NUL-terminated UTF-16 string that outlives the call.
        unsafe { AddFontResourceW(path.as_ptr()) };
        Ok(())
    }

    /// Tells open programs that the list of fonts changed.
    pub fn announce_fonts() {
        broadcast(WM_FONTCHANGE, None);
    }

    /// Sends a message to every window, waiting at most a second for each.
    fn broadcast(message: u32, text: Option<&str>) {
        let text = text.map(wide);
        let param = text.as_ref().map_or(0, |t| t.as_ptr() as isize);
        // SAFETY: `param` is zero or points at a NUL-terminated string that
        // outlives this synchronous call; a null result pointer is allowed.
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                message,
                0,
                param,
                SMTO_ABORTIFHUNG,
                1000,
                ptr::null_mut(),
            )
        };
    }

    /// Reads the current theme. Values that do not exist stay `None`.
    pub fn read_theme() -> Result<Theme> {
        let open = |path: &str| hkcu().open_subkey(path).ok();
        let text = |k: &Option<RegKey>, v: &str| {
            k.as_ref()
                .and_then(|k| k.get_value::<String, _>(v).ok())
                .unwrap_or_default()
        };
        let num = |k: &Option<RegKey>, v: &str| k.as_ref()?.get_value::<u32, _>(v).ok();
        let desktop = open(DESKTOP);
        let personalize = open(PERSONALIZE);
        let dwm = open(DWM);
        let accent = open(ACCENT);
        Ok(Theme {
            wallpaper: text(&desktop, "WallPaper"),
            wallpaper_style: text(&desktop, "WallpaperStyle"),
            tile_wallpaper: text(&desktop, "TileWallpaper"),
            apps_use_light_theme: num(&personalize, "AppsUseLightTheme"),
            system_uses_light_theme: num(&personalize, "SystemUsesLightTheme"),
            enable_transparency: num(&personalize, "EnableTransparency"),
            taskbar_accent: num(&personalize, "ColorPrevalence"),
            color_prevalence: num(&dwm, "ColorPrevalence"),
            dwm_accent_color: num(&dwm, "AccentColor"),
            colorization_color: num(&dwm, "ColorizationColor"),
            accent_color: num(&accent, "AccentColorMenu"),
            start_color: num(&accent, "StartColorMenu"),
            accent_palette: accent
                .as_ref()
                .and_then(|k| k.get_raw_value("AccentPalette").ok())
                .map(|v| util::hex(&v.bytes)),
            current_theme: open(THEMES)
                .and_then(|k| k.get_value("CurrentTheme").ok())
                .unwrap_or_default(),
        })
    }

    /// Writes the saved values. Every failure is reported, not swallowed.
    pub fn apply_theme(theme: &Theme) -> Result<()> {
        let create = |path: &str| -> Result<RegKey> {
            Ok(hkcu()
                .create_subkey(path)
                .with_context(|| format!("open HKCU\\{path}"))?
                .0)
        };
        let set = |key: &RegKey, name: &str, value: Option<u32>| -> Result<()> {
            if let Some(v) = value {
                key.set_value(name, &v)
                    .with_context(|| format!("write {name}"))?;
            }
            Ok(())
        };
        let personalize = create(PERSONALIZE)?;
        set(
            &personalize,
            "AppsUseLightTheme",
            theme.apps_use_light_theme,
        )?;
        set(
            &personalize,
            "SystemUsesLightTheme",
            theme.system_uses_light_theme,
        )?;
        set(
            &personalize,
            "EnableTransparency",
            theme.enable_transparency,
        )?;
        set(&personalize, "ColorPrevalence", theme.taskbar_accent)?;
        let dwm = create(DWM)?;
        set(&dwm, "ColorPrevalence", theme.color_prevalence)?;
        set(&dwm, "AccentColor", theme.dwm_accent_color)?;
        set(&dwm, "ColorizationColor", theme.colorization_color)?;
        let accent = create(ACCENT)?;
        set(
            &accent,
            "AccentColorMenu",
            theme.accent_color.filter(|c| *c != 0),
        )?;
        set(&accent, "StartColorMenu", theme.start_color)?;
        if let Some(bytes) = theme.accent_palette.as_deref().and_then(util::unhex) {
            accent
                .set_raw_value(
                    "AccentPalette",
                    &RegValue {
                        bytes: bytes.into(),
                        vtype: REG_BINARY,
                    },
                )
                .context("write AccentPalette")?;
        }
        if !theme.wallpaper.is_empty() {
            let desktop = create(DESKTOP)?;
            for (name, value) in [
                ("WallpaperStyle", &theme.wallpaper_style),
                ("TileWallpaper", &theme.tile_wallpaper),
            ] {
                if !value.is_empty() {
                    desktop
                        .set_value(name, value)
                        .with_context(|| format!("write {name}"))?;
                }
            }
            let path = wide(&theme.wallpaper);
            // SAFETY: `path` is a NUL-terminated UTF-16 string that outlives
            // the call, as SPI_SETDESKWALLPAPER requires.
            let ok = unsafe {
                SystemParametersInfoW(
                    SPI_SETDESKWALLPAPER,
                    0,
                    path.as_ptr().cast_mut().cast(),
                    SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error()).context("set the wallpaper");
            }
        }
        // Without this, open windows keep the old colors.
        broadcast(WM_SETTINGCHANGE, Some("ImmersiveColorSet"));
        Ok(())
    }

    /// Your current default apps as (link type or extension, program id).
    pub fn default_apps() -> Vec<(String, String)> {
        let mut out = BTreeMap::new();
        for base in [
            r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations",
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts",
        ] {
            let Ok(root) = hkcu().open_subkey(base) else {
                continue;
            };
            for kind in root.enum_keys().flatten() {
                // Newer versions of Windows keep a second, more recent choice.
                let prog = [r"UserChoiceLatest\ProgId", "UserChoice"]
                    .iter()
                    .find_map(|choice| {
                        root.open_subkey(format!(r"{kind}\{choice}"))
                            .ok()?
                            .get_value::<String, _>("ProgId")
                            .ok()
                    });
                if let Some(prog) = prog {
                    out.insert(kind, prog);
                }
            }
        }
        out.into_iter().collect()
    }

    /// A readable name for a program id, when Windows knows one.
    pub fn program_name(prog_id: &str) -> Option<String> {
        let root = RegKey::predef(winreg::enums::HKEY_CLASSES_ROOT)
            .open_subkey(prog_id)
            .ok()?;
        // Prefer the app's own name. Values that start with `@` point to a
        // translated text and cannot be shown.
        [
            root.open_subkey("Application")
                .and_then(|k| k.get_value::<String, _>("ApplicationName")),
            root.get_value::<String, _>("FriendlyTypeName"),
            root.get_value::<String, _>(""),
        ]
        .into_iter()
        .flatten()
        .find(|s| !s.trim().is_empty() && !s.starts_with('@'))
    }
}

/// Stand-ins for other systems, so that the demo and the tests run there.
#[cfg(not(windows))]
mod imp {
    use std::path::{Path, PathBuf};

    use anyhow::{Result, bail};

    use super::{Font, Program, Scope, Theme};

    /// Always false.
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
    /// Always `None`, so folders are looked up in the home folder.
    pub fn known_folder(_: &str) -> Option<PathBuf> {
        None
    }
    /// Always `None`.
    pub fn font_dir(_: Scope) -> Option<PathBuf> {
        None
    }
    /// Always an error.
    pub fn fonts(_: Scope) -> Result<Vec<Font>> {
        bail!("fonts can only be captured on Windows")
    }
    /// Always false.
    pub fn ships_with_windows(_: &Path) -> bool {
        false
    }
    /// Always an error.
    pub fn register_font(_: &str, _: &Path, _: Scope) -> Result<()> {
        bail!("fonts can only be restored on Windows")
    }
    /// Does nothing.
    pub fn announce_fonts() {}
    /// Always an error.
    pub fn read_theme() -> Result<Theme> {
        bail!("the theme can only be captured on Windows")
    }
    /// Always an error.
    pub fn apply_theme(_: &Theme) -> Result<()> {
        bail!("the theme can only be restored on Windows")
    }
    /// Always empty.
    pub fn default_apps() -> Vec<(String, String)> {
        Vec::new()
    }
    /// Always `None`.
    pub fn program_name(_: &str) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_is_converted_from_abgr() {
        let theme = Theme {
            accent_color: Some(0xffd4_7800),
            ..Default::default()
        };
        assert_eq!(theme.accent_hex().unwrap(), "#0078D4");
        assert_eq!(Theme::default().accent_hex(), None);
    }

    #[test]
    fn reads_v01_theme() {
        let t: Theme = serde_json::from_str(r#"{"wallpaper":"C:\\a.jpg","wallpaper_style":"10","tile_wallpaper":"0","apps_use_light_theme":0,"system_uses_light_theme":1,"color_prevalence":0,"accent_color":4292114432,"current_theme":""}"#).unwrap();
        assert!(t.is_dark());
        assert_eq!(t.accent_palette, None);
    }
}
