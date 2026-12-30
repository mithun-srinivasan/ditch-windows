//! User configuration, stored as YAML and compatible with v0.1 files.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::modules::MODULE_NAMES;
use crate::util;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictMode {
    /// Rename the existing file to `.bak`, then restore.
    #[default]
    OverwriteKeepBak,
    /// Leave existing files alone.
    Skip,
    /// Ask for every file that differs.
    AskPerItem,
}

impl ConflictMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::OverwriteKeepBak => "restore, keep existing as .bak",
            Self::Skip => "keep existing, skip restored",
            Self::AskPerItem => "ask for each file",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::OverwriteKeepBak => Self::Skip,
            Self::Skip => Self::AskPerItem,
            Self::AskPerItem => Self::OverwriteKeepBak,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub enabled_modules: Vec<String>,
    /// Folders relative to your home folder.
    #[serde(default, deserialize_with = "util::null_default")]
    pub include_globs: Vec<String>,
    /// restic exclude patterns.
    #[serde(default, deserialize_with = "util::null_default")]
    pub exclude_globs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub repo_url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub restic_path: String,
    pub default_profile: String,
    pub profiles: BTreeMap<String, Profile>,
    pub conflict_mode: ConflictMode,
    /// v0.1 spelling of `conflict_mode: ask_per_item`.
    #[serde(skip_serializing)]
    pub ask_per_item: bool,
    pub verify_after_backup: bool,
    /// Reinstall the exact app versions from the backup instead of the latest.
    pub pin_app_versions: bool,
}

impl Default for Config {
    fn default() -> Self {
        let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let excludes = list(&[
            "**/node_modules/**",
            "**/.cache/**",
            "**/*.tmp",
            "**/$RECYCLE.BIN/**",
            "**/System Volume Information/**",
        ]);
        let daily = Profile {
            enabled_modules: list(&MODULE_NAMES),
            include_globs: list(&["Documents", "Desktop", "Pictures", "Downloads"]),
            exclude_globs: excludes.clone(),
        };
        let full = Profile {
            include_globs: list(&[
                "Documents",
                "Desktop",
                "Pictures",
                "Downloads",
                "Music",
                "Videos",
            ]),
            ..daily.clone()
        };
        Self {
            repo_url: String::new(),
            restic_path: String::new(),
            default_profile: "daily".into(),
            profiles: BTreeMap::from([("daily".into(), daily), ("full".into(), full)]),
            conflict_mode: ConflictMode::default(),
            ask_per_item: false,
            verify_after_backup: false,
            pin_app_versions: false,
        }
    }
}

impl Config {
    /// Loads a config. A missing file yields the defaults.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
        };
        Self::parse(&text).with_context(|| format!("invalid config {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let mut cfg: Self = serde_yaml_ng::from_str(text)?;
        if cfg.ask_per_item {
            cfg.conflict_mode = ConflictMode::AskPerItem;
        }
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        util::write_atomic(path, serde_yaml_ng::to_string(self)?.as_bytes())
    }

    pub fn profile(&self, name: Option<&str>) -> Result<(String, Profile)> {
        let name = name.unwrap_or(&self.default_profile);
        let profile = self.profiles.get(name).with_context(|| {
            let have = self.profiles.keys().cloned().collect::<Vec<_>>().join(", ");
            format!("there is no profile called \"{name}\" (available: {have})")
        })?;
        Ok((name.to_string(), profile.clone()))
    }

    pub fn validate(&self) -> Result<()> {
        if !self.profiles.contains_key(&self.default_profile) {
            bail!(
                "default_profile \"{}\" is not defined",
                self.default_profile
            );
        }
        for (name, p) in &self.profiles {
            if p.enabled_modules.is_empty() {
                bail!("profile \"{name}\" has no enabled_modules");
            }
            for m in &p.enabled_modules {
                if !MODULE_NAMES.contains(&m.as_str()) {
                    bail!(
                        "profile \"{name}\" uses unknown module \"{m}\" (available: {})",
                        MODULE_NAMES.join(", ")
                    );
                }
            }
            for g in &p.include_globs {
                include_folder(g).with_context(|| format!("profile \"{name}\""))?;
            }
        }
        Ok(())
    }
}

/// Turns an include entry such as `Documents/**` into the folder it names.
pub fn include_folder(pattern: &str) -> Result<String> {
    let text = pattern.trim().replace('\\', "/");
    if text.starts_with('/') || text.contains(':') {
        bail!("include path \"{pattern}\" must be relative to your home folder");
    }
    if text.split('/').any(|p| p == "..") {
        bail!("include path \"{pattern}\" may not use \"..\"");
    }
    let end = text.find(['*', '?', '[']).unwrap_or(text.len());
    let folder = text[..end].trim_matches('/');
    let folder = folder.strip_prefix("./").unwrap_or(folder);
    if folder.is_empty() || folder == "." {
        bail!("include path \"{pattern}\" must name a folder");
    }
    Ok(folder.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_round_trip() {
        let cfg = Config::default();
        cfg.validate().unwrap();
        let text = serde_yaml_ng::to_string(&cfg).unwrap();
        assert_eq!(Config::parse(&text).unwrap(), cfg);
    }

    #[test]
    fn reads_v01_config() {
        let cfg = Config::parse(
            "repo_url: D:\\repo\ndefault_profile: daily\nprofiles:\n  daily:\n    enabled_modules: [winget, files]\n    include_globs: [Documents/**]\n    exclude_globs: []\nconflict_mode: overwrite_keep_bak\nask_per_item: true\nverify_after_backup: true\n",
        )
        .unwrap();
        assert_eq!(cfg.repo_url, "D:\\repo");
        assert_eq!(cfg.conflict_mode, ConflictMode::AskPerItem);
        assert!(cfg.verify_after_backup);
        assert!(!cfg.pin_app_versions);
    }

    #[test]
    fn rejects_bad_values() {
        assert!(Config::parse("conflict_mode: destroy").is_err());
        assert!(Config::parse("default_profile: nope").is_err());
        assert!(Config::parse("profiles: {daily: {enabled_modules: [registry]}}").is_err());
    }

    #[test]
    fn include_folders() {
        assert_eq!(include_folder("Documents/**").unwrap(), "Documents");
        assert_eq!(include_folder("src\\work\\").unwrap(), "src/work");
        assert_eq!(include_folder("./notes..old").unwrap(), "notes..old");
        for bad in ["", "**", "C:\\x", "/etc", "\\\\nas\\x", "a/../../b", "."] {
            assert!(include_folder(bad).is_err(), "{bad}");
        }
    }
}
