//! Which app opens which link or file type.
//!
//! Windows protects these choices with a per-user hash and ignores imports for
//! existing accounts, so they are saved as a checklist instead of pretending
//! to restore them.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Captured, Module, Restored};
use crate::engine::{Engine, ModulePreview};
use crate::manifest::ModuleStatus;
use crate::restore_files::write_checklist;
use crate::util::{self, count};
use crate::{paths, platform};

/// The `default-apps` module.
pub struct DefaultApps;

/// Contents of `defaultapps.json`.
#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    /// When the choices were read.
    captured_at: DateTime<Utc>,
    /// One entry for each link or file type.
    #[serde(default)]
    associations: Vec<Association>,
}

/// One choice, such as `.pdf` opening in a certain reader.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Association {
    /// A link type such as `https`, or an extension such as `.pdf`.
    kind: String,
    /// Name of the app, for people.
    program: String,
    /// Windows' internal name for the app.
    prog_id: String,
}

impl Module for DefaultApps {
    fn name(&self) -> &'static str {
        "default-apps"
    }

    /// Reads the choices and looks up a readable name for each app.
    fn backup(&self, _: &Engine, _id: &str, dir: &Path) -> Result<Captured> {
        let associations: Vec<_> = platform::default_apps()
            .into_iter()
            .map(|(kind, prog_id)| Association {
                program: platform::program_name(&prog_id).unwrap_or_else(|| prog_id.clone()),
                kind,
                prog_id,
            })
            .collect();
        let items = associations.len();
        util::write_json(
            &dir.join("defaultapps.json"),
            &Saved {
                captured_at: Utc::now(),
                associations,
            },
        )?;
        Ok(Captured {
            items,
            details: format!("{} saved as a checklist", count(items, "choice")),
            ..Default::default()
        })
    }

    /// Counts the choices.
    fn preview(&self, _: &Engine, dir: &Path, _: &ModuleStatus) -> Result<ModulePreview> {
        let associations = load(dir)?;
        Ok(ModulePreview {
            details: format!("checklist of {}", count(associations.len(), "choice")),
            notes: vec![if cfg!(windows) {
                "Windows only lets you change these yourself, in Settings".into()
            } else {
                "A reminder of what you used; Linux has its own apps".into()
            }],
            ..Default::default()
        })
    }

    /// Writes the checklist. It changes no settings.
    fn restore(&self, _: &Engine, dir: &Path, _: &ModuleStatus) -> Result<Restored> {
        let path = paths::restored_dir().join("default-apps.md");
        write_checklist(&path, checklist(&load(dir)?).as_bytes())?;
        Ok(Restored {
            notes: vec![if cfg!(windows) {
                format!(
                    "Open Settings > Apps > Default apps and follow {}",
                    path.display()
                )
            } else {
                format!("What opened which file on Windows: {}", path.display())
            }],
            ..Default::default()
        })
    }
}

/// Reads current backups, and the DISM XML that v0.1 saved.
fn load(dir: &Path) -> Result<Vec<Association>> {
    let saved: Saved = util::read_json(&dir.join("defaultapps.json"))?;
    let xml_path = dir.join("DefaultAppAssociations.xml");
    if !saved.associations.is_empty() || !xml_path.is_file() {
        return Ok(saved.associations);
    }
    let text = std::fs::read_to_string(&xml_path)?;
    let doc = roxmltree::Document::parse(text.trim_start_matches('\u{feff}'))?;
    if !doc.root_element().has_tag_name("DefaultAssociations") {
        bail!("unexpected default-app file");
    }
    Ok(doc
        .descendants()
        .filter(|n| n.has_tag_name("Association"))
        .map(|n| {
            let get = |a: &str| n.attribute(a).unwrap_or_default().to_string();
            Association {
                kind: get("Identifier"),
                program: get("ApplicationName"),
                prog_id: get("ProgId"),
            }
        })
        .collect())
}

/// The choices as a Markdown list, grouped by app, because that is how Settings
/// asks for them.
fn checklist(associations: &[Association]) -> String {
    let mut by_program = std::collections::BTreeMap::<&str, Vec<&str>>::new();
    for a in associations {
        by_program.entry(&a.program).or_default().push(&a.kind);
    }
    let mut out = String::from("# Default apps\n\n");
    out.push_str(if cfg!(windows) {
        "Open Settings > Apps > Default apps, pick each app and set these.\n\n"
    } else {
        "What opened which link or file on Windows.\n\n"
    });
    for (program, kinds) in by_program {
        let _ = writeln!(out, "- [ ] {program}: {}", kinds.join(", "));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_v01_dism_export() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("defaultapps.json"),
            r#"{"captured_at":"2025-01-02T03:04:05Z","association_count":1,"format":"dism"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("DefaultAppAssociations.xml"),
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?><DefaultAssociations><Association Identifier=\".pdf\" ProgId=\"X\" ApplicationName=\"Reader\"/></DefaultAssociations>",
        )
        .unwrap();
        let list = load(dir.path()).unwrap();
        assert!(checklist(&list).contains("- [ ] Reader: .pdf"));
    }
}
