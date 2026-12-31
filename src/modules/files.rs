//! Your folders. restic does the copying, deduplication and encryption.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Captured, Module, Restored};
use crate::config::include_folder;
use crate::engine::{Engine, Event, ModulePreview};
use crate::manifest::ModuleStatus;
use crate::restic::{BackupOptions, snapshot_path};
use crate::restore_files::{Stats, merge_tree};
use crate::util::{self, count, human_bytes, null_default};
use crate::{platform, storage};

/// The `files` module.
pub struct Files;

/// Contents of `files.json`: how to find each folder in the snapshot.
#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    /// When the folders were saved.
    captured_at: DateTime<Utc>,
    /// The home folder on the old PC.
    source_home: String,
    /// Folder names as configured, such as `Documents`.
    #[serde(deserialize_with = "null_default")]
    roots: Vec<String>,
    /// Where each root really was. v0.1 always used `source_home/root`.
    #[serde(default)]
    sources: Vec<String>,
    /// The patterns that were left out, for reference.
    #[serde(default, deserialize_with = "null_default")]
    excludes: Vec<String>,
    /// Whether a shadow copy was used.
    #[serde(default)]
    vss: bool,
}

impl Saved {
    /// Reads and checks the record.
    fn load(dir: &Path) -> Result<Self> {
        let saved: Self = util::read_json(&dir.join("files.json"))?;
        if saved.roots.is_empty() || saved.source_home.is_empty() {
            bail!("the list of saved folders is empty");
        }
        if !saved.sources.is_empty() && saved.sources.len() != saved.roots.len() {
            bail!("the list of saved folders is damaged");
        }
        Ok(saved)
    }

    /// Each root with its original path.
    fn folders(&self) -> Vec<(&str, String)> {
        self.roots
            .iter()
            .enumerate()
            .map(|(i, root)| {
                let source = self.sources.get(i).cloned().unwrap_or_else(|| {
                    format!("{}/{root}", self.source_home.trim_end_matches(['\\', '/']))
                });
                (root.as_str(), source)
            })
            .collect()
    }
}

/// Where a configured folder is on this PC, following moved known folders
/// such as Documents inside OneDrive.
fn locate(e: &Engine, root: &str) -> Result<PathBuf> {
    if e.real_home {
        let (first, rest) = root.split_once('/').unwrap_or((root, ""));
        if let Some(known) = platform::known_folder(first) {
            return if rest.is_empty() {
                Ok(known)
            } else {
                util::safe_join(&known, rest)
            };
        }
    }
    util::safe_join(&e.home, root)
}

impl Module for Files {
    fn name(&self) -> &'static str {
        "files"
    }

    /// Works out where each folder really is, then saves them all as one
    /// snapshot.
    fn backup(&self, e: &Engine, id: &str, dir: &Path) -> Result<Captured> {
        let mut captured = Captured::default();
        let (mut roots, mut sources) = (Vec::new(), Vec::<PathBuf>::new());
        // Find each folder on this PC. Two names can lead to the same one.
        for pattern in &e.profile.include_globs {
            let root = include_folder(pattern)?;
            let source = locate(e, &root)?;
            if roots.contains(&root) || sources.contains(&source) {
                continue;
            }
            if !source.is_dir() {
                captured
                    .warnings
                    .push(format!("{root} was not found at {}", source.display()));
                continue;
            }
            roots.push(root);
            sources.push(source);
        }
        if roots.is_empty() {
            bail!("none of the folders in this profile exist");
        }
        let mut excludes = e.profile.exclude_globs.clone();
        // Never back up the repository into itself.
        if let Some(repo) = storage::local_path(&e.restic.repo) {
            excludes.push(literal(&repo.to_string_lossy()));
        }
        excludes.push(literal(&e.data_dir.to_string_lossy()));
        // Only administrators can read files that other programs have open.
        let vss = platform::is_elevated();
        util::write_json(
            &dir.join("files.json"),
            &Saved {
                captured_at: Utc::now(),
                source_home: e.home.to_string_lossy().into_owned(),
                sources: sources
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                roots: roots.clone(),
                excludes: excludes.clone(),
                vss,
            },
        )?;
        e.say(format!("Saving {}", roots.join(", ")));
        let mut tags = e.tags(id, "files");
        tags.push("module=files".into());
        let saved = e.restic.backup(
            &sources,
            &BackupOptions {
                tags,
                excludes: &excludes,
                vss,
            },
            &|p| e.emit(Event::Progress(p)),
        )?;
        // The backup is good, but say what is not in it.
        if !saved.unreadable.is_empty() {
            for line in &saved.unreadable {
                e.say(format!("Not saved: {line}"));
            }
            let hint = if vss {
                ""
            } else {
                "; run as administrator to include files that are open in other apps"
            };
            captured.warnings.push(format!(
                "{} could not be read, for example {}{hint}",
                count(saved.unreadable.len(), "item"),
                saved.unreadable[0]
            ));
        }
        captured.items = saved.files as usize;
        captured.details = format!(
            "{}, {}",
            count(saved.files as usize, "file"),
            human_bytes(saved.bytes)
        );
        captured.snapshots.push(saved.snapshot);
        Ok(captured)
    }

    /// Lists the snapshot and counts the files that already exist here.
    fn preview(&self, e: &Engine, dir: &Path, status: &ModuleStatus) -> Result<ModulePreview> {
        let saved = Saved::load(dir)?;
        let snapshot = snapshot(status)?;
        let mut folders = Vec::new();
        for (root, source) in saved.folders() {
            folders.push((format!("{}/", snapshot_path(&source)), locate(e, root)?));
        }
        let mut p = ModulePreview::default();
        e.restic.list_files(snapshot, |path, size| {
            let found = folders
                .iter()
                .find_map(|(prefix, target)| Some((path.strip_prefix(prefix.as_str())?, target)));
            if let Some((rel, target)) = found {
                p.files += 1;
                p.bytes += size;
                p.existing += u64::from(target.join(rel).exists());
            }
        })?;
        if p.files == 0 && status.item_count > 0 {
            bail!("the saved files could not be found in the backup");
        }
        p.details = format!(
            "{}, {} in {}",
            count(p.files as usize, "file"),
            human_bytes(p.bytes),
            saved.roots.join(", ")
        );
        Ok(p)
    }

    /// Restores folder by folder into a private folder, then moves the files
    /// into place.
    fn restore(&self, e: &Engine, dir: &Path, status: &ModuleStatus) -> Result<Restored> {
        let saved = Saved::load(dir)?;
        let snapshot = snapshot(status)?;
        // One folder at a time, so that a problem with one spares the others.
        let mut result = Restored::default();
        let mut total = Stats::default();
        let mut policy = e.policy();
        for (root, source) in saved.folders() {
            e.say(format!("Restoring {root}"));
            let target = locate(e, root)?;
            let stage = e.temp_dir("files")?;
            let restored = e
                .restic
                .restore(snapshot, &source, stage.path(), &|p| {
                    e.emit(Event::Progress(p));
                })
                .and_then(|failed| {
                    // Files that failed are reported; the rest goes in place.
                    let mut stats = merge_tree(stage.path(), &target, &mut policy)?;
                    let named = failed.into_iter().map(|line| format!("{root}{line}"));
                    stats.failed.extend(named);
                    Ok(stats)
                });
            // Stopping ends the restore. Any other problem only costs this
            // folder.
            match restored {
                Ok(stats) => total.add(stats),
                Err(err) if err.is::<crate::proc::Cancelled>() => return Err(err),
                Err(err) => result.warnings.push(format!("{root}: {err:#}")),
            }
        }
        result.notes.push(format!(
            "{} restored, {} already up to date, {} skipped",
            count(total.restored, "file"),
            total.unchanged,
            total.skipped
        ));
        if total.kept_as_bak > 0 {
            result.notes.push(format!(
                "{} kept as .bak",
                count(total.kept_as_bak, "existing file")
            ));
        }
        if total.links > 0 {
            result.warnings.push(format!(
                "{} not recreated",
                count(total.links, "symbolic link")
            ));
        }
        if let Some(first) = total.failed.first() {
            for line in &total.failed {
                e.say(format!("Not restored: {line}"));
            }
            result.warnings.push(format!(
                "{} could not be restored, for example {first}",
                count(total.failed.len(), "file")
            ));
        }
        Ok(result)
    }
}

/// A restic pattern that matches exactly this path. Without it, the folder
/// `Backups [old]` would not match itself.
fn literal(path: &str) -> String {
    let mut out = String::new();
    for c in path.chars() {
        match c {
            '[' | '*' | '?' => out.extend(['[', c, ']']),
            // On Windows, this only separates folders.
            '\\' if !cfg!(windows) => out.push_str(r"\\"),
            _ => out.push(c),
        }
    }
    out
}

/// The snapshot that holds the files.
fn snapshot(status: &ModuleStatus) -> Result<&str> {
    status
        .snapshots
        .first()
        .map(String::as_str)
        .context("the saved files are missing from this backup")
}
