//! Runs modules and stores or reads backups. Shared by the CLI, TUI and demo.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local, Utc};
use tempfile::TempDir;

use crate::config::{Config, ConflictMode, Profile};
use crate::manifest::{Manifest, ModuleStatus, SCHEMA_VERSION};
use crate::modules::Module;
use crate::restic::{BackupOptions, Progress, Restic, TOOL_TAG};
use crate::restore_files::{Choice, Policy};
use crate::{paths, platform, proc, storage, util};

#[derive(Debug, Clone)]
pub enum Event {
    /// A module started.
    Started(String),
    /// A module ended.
    Finished(String, State),
    Message(String),
    Progress(Progress),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Done,
    Warning,
    Skipped,
    Failed,
}

/// The outcome of restoring or checking one module.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub module: String,
    pub state: State,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BackupInfo {
    pub id: String,
    pub time: DateTime<Local>,
    pub hostname: String,
}

#[derive(Debug, Clone, Default)]
pub struct ModulePreview {
    pub name: String,
    /// Why this module cannot be restored, if it cannot.
    pub unavailable: Option<String>,
    pub details: String,
    pub files: u64,
    pub bytes: u64,
    /// Files already present at the destination.
    pub existing: u64,
    pub notes: Vec<String>,
}

/// A backup whose metadata has been restored to a private folder and checked.
pub struct OpenBackup {
    pub manifest: Manifest,
    stage: TempDir,
}

impl OpenBackup {
    pub fn module_dir(&self, name: &str) -> PathBuf {
        self.stage.path().join("modules").join(name)
    }
}

pub type Sink = Box<dyn Fn(Event) + Send>;
pub type Ask = Box<dyn Fn(&Path) -> Choice + Send>;

pub struct Engine {
    pub restic: Restic,
    pub config: Config,
    pub profile: Profile,
    pub home: PathBuf,
    /// False in the demo: never look at the real user's folders or registry.
    pub real_home: bool,
    pub modules: Vec<Box<dyn Module>>,
    pub sink: Sink,
    pub ask: Option<Ask>,
    /// Root for ditch-windows' own files.
    pub data_dir: PathBuf,
}

impl Engine {
    pub fn say(&self, text: impl Into<String>) {
        self.emit(Event::Message(text.into()));
    }

    pub fn emit(&self, event: Event) {
        self.log(&event);
        (self.sink)(event);
    }

    pub fn policy(&self) -> Policy<'_> {
        Policy {
            mode: self.config.conflict_mode,
            ask: self
                .ask
                .as_ref()
                .map(|a| a.as_ref() as &dyn Fn(&Path) -> Choice),
        }
    }

    /// Appends to today's log. Logging problems never stop a backup.
    fn log(&self, event: &Event) {
        let text = match event {
            Event::Progress(_) => return,
            Event::Started(m) => format!("{m}: started"),
            Event::Finished(m, s) => format!("{m}: {s:?}"),
            Event::Message(m) => m.clone(),
        };
        let dir = self.data_dir.join("logs");
        let _ = fs::create_dir_all(&dir);
        let now = Utc::now();
        let file = dir.join(format!("ditch-windows-{}.log", now.format("%Y%m%d")));
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
            let _ = writeln!(f, "{} {text}", now.format("%Y-%m-%dT%H:%M:%SZ"));
        }
    }

    /// A private folder that is removed when dropped.
    pub fn temp_dir(&self, purpose: &str) -> Result<TempDir> {
        let root = self.data_dir.join("tmp");
        fs::create_dir_all(&root).with_context(|| format!("create {}", root.display()))?;
        tempfile::Builder::new()
            .prefix(&format!("{purpose}-"))
            .tempdir_in(&root)
            .context("create a temporary folder")
    }

    /// Removes leftovers from a run that was killed or lost power.
    pub fn sweep_temp(&self) {
        const DAY: Duration = Duration::from_secs(24 * 60 * 60);
        let Ok(entries) = fs::read_dir(self.data_dir.join("tmp")) else {
            return;
        };
        for entry in entries.flatten() {
            let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| {
                SystemTime::now()
                    .duration_since(t)
                    .is_ok_and(|age| age > DAY)
            });
            if old && entry.path().is_dir() {
                wipe(&entry.path());
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }

    pub fn tags(&self, id: &str, kind: &str) -> Vec<String> {
        vec![
            format!("backup={id}"),
            format!("kind={kind}"),
            TOOL_TAG.into(),
        ]
    }

    fn module(&self, name: &str) -> Option<&dyn Module> {
        self.modules
            .iter()
            .find(|m| m.name() == name)
            .map(|m| m.as_ref())
    }

    // ---- Backup ------------------------------------------------------------

    pub fn backup(&self, enabled: &[String]) -> Result<Manifest> {
        if enabled.is_empty() {
            bail!("choose at least one thing to back up");
        }
        if let Some(bad) = enabled.iter().find(|n| self.module(n).is_none()) {
            bail!("unknown module \"{bad}\"");
        }
        self.sweep_temp();
        if !self.restic.exists()? {
            self.restic.init()?;
            self.say("Created a new encrypted repository");
        }
        let id = paths::new_backup_id()?;
        let clock = Instant::now();
        let mut manifest = Manifest {
            schema_version: SCHEMA_VERSION,
            backup_id: id.clone(),
            tool_version: env!("CARGO_PKG_VERSION").into(),
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            hostname: platform::hostname(),
            username: platform::username(),
            windows_build: platform::windows_build(),
            started_utc: Utc::now(),
            completed_utc: Utc::now(),
            duration_ms: 0,
            repo_info: storage::redact(&self.restic.repo),
            modules: BTreeMap::new(),
            hashes: BTreeMap::new(),
            snapshot_ids: Vec::new(),
            partial: false,
        };
        let stage = self.temp_dir("backup")?;

        for module in self
            .modules
            .iter()
            .filter(|m| enabled.iter().any(|n| n == m.name()))
        {
            proc::check_cancelled()?;
            let name = module.name();
            self.emit(Event::Started(name.into()));
            let dir = stage.path().join("modules").join(name);
            fs::create_dir_all(&dir)?;
            let started = Instant::now();
            let mut status = ModuleStatus {
                name: name.into(),
                ..Default::default()
            };
            let result = module.backup(self, &id, &dir).and_then(|captured| {
                let hashes = util::hash_dir(&dir)?;
                Ok((captured, hashes))
            });
            let state = match result {
                Ok((captured, hashes)) => {
                    status.success = true;
                    status.item_count = captured.items;
                    status.details = captured.details;
                    status.warnings = captured.warnings;
                    status.hash = util::digest_hashes(&hashes);
                    status.snapshots = captured.snapshots;
                    manifest.snapshot_ids.extend(status.snapshots.clone());
                    manifest.hashes.extend(
                        hashes
                            .into_iter()
                            .map(|(k, v)| (format!("modules/{name}/{k}"), v)),
                    );
                    if status.warnings.is_empty() {
                        State::Done
                    } else {
                        State::Warning
                    }
                }
                Err(e) if e.is::<proc::Cancelled>() => return Err(e),
                Err(e) => {
                    status.error = format!("{e:#}");
                    State::Failed
                }
            };
            for line in status.warnings.iter().chain([&status.error]) {
                if !line.is_empty() {
                    self.say(format!("{name}: {line}"));
                }
            }
            if state != State::Done {
                manifest.partial = true;
            }
            status.duration_ms = started.elapsed().as_millis() as u64;
            manifest.modules.insert(name.into(), status);
            self.emit(Event::Finished(name.into(), state));
        }
        if !manifest.modules.values().any(|m| m.success) {
            bail!("nothing could be backed up, so no backup was saved");
        }

        manifest.completed_utc = Utc::now();
        manifest.duration_ms = clock.elapsed().as_millis() as u64;
        util::write_json(&stage.path().join("manifest.json"), &manifest)?;
        let saved = self.restic.backup(
            &[stage.path().to_path_buf()],
            &BackupOptions {
                tags: self.tags(&id, "metadata"),
                excludes: &[],
                vss: false,
            },
            &|_| {},
        )?;
        if let Some(problem) = saved.unreadable.first() {
            bail!("the backup record could not be saved completely: {problem}");
        }
        manifest.snapshot_ids.push(saved.snapshot);
        // A readable local copy. The repository is what counts.
        let copy = self
            .data_dir
            .join("backups")
            .join(&id)
            .join("manifest.json");
        if let Err(e) = util::write_json(&copy, &manifest) {
            self.say(format!("Could not write the local manifest copy: {e:#}"));
        }
        if self.config.verify_after_backup {
            self.say("Verifying the repository");
            self.restic.verify(false)?;
        }
        Ok(manifest)
    }

    // ---- Reading backups ---------------------------------------------------

    pub fn list(&self) -> Result<Vec<BackupInfo>> {
        Ok(self
            .restic
            .snapshots(&["kind=metadata", TOOL_TAG])?
            .into_iter()
            .filter_map(|s| {
                Some(BackupInfo {
                    id: s.tag("backup")?.to_string(),
                    time: s.time.with_timezone(&Local),
                    hostname: s.hostname.clone(),
                })
            })
            .collect())
    }

    /// Opens a backup by id, unique id prefix, or the newest when `None`.
    pub fn open(&self, id: Option<&str>) -> Result<OpenBackup> {
        let snaps = self.restic.snapshots(&["kind=metadata", TOOL_TAG])?;
        if snaps.is_empty() {
            bail!("this repository has no ditch-windows backups yet");
        }
        let snap = match id.filter(|i| !i.eq_ignore_ascii_case("latest")) {
            None => &snaps[0],
            Some(want) => {
                let id_of = |s: &crate::restic::Snapshot| s.tag("backup").unwrap_or("").to_string();
                let exact = snaps.iter().find(|s| id_of(s) == want);
                let mut similar = snaps
                    .iter()
                    .filter(|s| !want.is_empty() && id_of(s).starts_with(want));
                match (exact, similar.next(), similar.next()) {
                    (Some(s), ..) | (None, Some(s), None) => s,
                    (None, Some(_), Some(_)) => {
                        bail!("more than one backup starts with \"{want}\"; type more of the id")
                    }
                    _ => bail!("there is no backup \"{want}\"; run `ditch-windows list`"),
                }
            }
        };
        let source = snap
            .paths
            .first()
            .context("the backup record has no path")?;
        let stage = self.temp_dir("open")?;
        self.restic
            .restore(&snap.id, source, stage.path(), &|_| {})?;
        let manifest = Manifest::read(&stage.path().join("manifest.json"))?;
        let problems = util::verify_hashes(stage.path(), &manifest.hashes);
        if !problems.is_empty() {
            bail!("this backup is damaged: {}", problems.join("; "));
        }
        Ok(OpenBackup { manifest, stage })
    }

    /// Describes what a restore would do. Writes nothing.
    pub fn preview(&self, backup: &OpenBackup) -> Vec<ModulePreview> {
        backup
            .manifest
            .modules
            .iter()
            .map(|(name, status)| {
                let unavailable = |why: String| ModulePreview {
                    name: name.clone(),
                    unavailable: Some(why),
                    ..Default::default()
                };
                if !status.success {
                    let why = if status.error.is_empty() {
                        "not in this backup".into()
                    } else {
                        format!("not saved: {}", status.error)
                    };
                    return unavailable(why);
                }
                let Some(module) = self.module(name) else {
                    return unavailable("not supported by this version".into());
                };
                match module.preview(self, &backup.module_dir(name), status) {
                    Ok(mut p) => {
                        p.name = name.clone();
                        p.notes.extend(status.warnings.clone());
                        p
                    }
                    Err(e) => unavailable(format!("{e:#}")),
                }
            })
            .collect()
    }

    pub fn restore(&self, backup: &OpenBackup, selected: &[String]) -> Result<Vec<Outcome>> {
        for name in selected {
            if !backup.manifest.modules.contains_key(name) {
                bail!("this backup has no \"{name}\"");
            }
        }
        let mut out = Vec::new();
        for (name, status) in &backup.manifest.modules {
            if !selected.contains(name) {
                continue;
            }
            self.emit(Event::Started(name.clone()));
            let (state, notes) = match self.module(name) {
                _ if !status.success => (State::Skipped, vec!["not in this backup".into()]),
                None => (State::Skipped, vec!["not supported by this version".into()]),
                Some(module) => match module.restore(self, &backup.module_dir(name), status) {
                    Ok(r) if r.warnings.is_empty() => (State::Done, r.notes),
                    Ok(mut r) => {
                        r.notes.append(&mut r.warnings);
                        (State::Warning, r.notes)
                    }
                    Err(e) if e.is::<proc::Cancelled>() => return Err(e),
                    Err(e) => (State::Failed, vec![format!("{e:#}")]),
                },
            };
            for note in &notes {
                self.say(format!("{name}: {note}"));
            }
            self.emit(Event::Finished(name.clone(), state));
            out.push(Outcome {
                module: name.clone(),
                state,
                notes,
            });
        }
        Ok(out)
    }

    /// Checks the repository, then the backup record and each module's data.
    pub fn verify(&self, id: Option<&str>, read_data: bool) -> Result<(String, Vec<Outcome>)> {
        self.say(if read_data {
            "Reading back all stored data"
        } else {
            "Checking the repository"
        });
        self.restic.verify(read_data)?;
        self.say("Checking the backup record");
        let backup = self.open(id)?;
        let mut out = Vec::new();
        for (name, status) in &backup.manifest.modules {
            let dir = backup.module_dir(name);
            let (state, notes) = match self.module(name) {
                _ if !status.success => {
                    (State::Skipped, vec![format!("not saved: {}", status.error)])
                }
                None => (State::Skipped, vec!["not supported by this version".into()]),
                Some(module) => match module.preview(self, &dir, status) {
                    Ok(p) => (State::Done, vec![p.details]),
                    Err(e) => (State::Failed, vec![format!("{e:#}")]),
                },
            };
            self.emit(Event::Finished(name.clone(), state));
            out.push(Outcome {
                module: name.clone(),
                state,
                notes,
            });
        }
        Ok((backup.manifest.backup_id.clone(), out))
    }
}

/// Overwrites every file with zeros. Best effort: SSDs may keep old blocks.
pub fn wipe(dir: &Path) {
    for entry in walkdir::WalkDir::new(dir).into_iter().flatten() {
        if entry.file_type().is_file()
            && let Ok(meta) = entry.metadata()
            && let Ok(mut f) = fs::OpenOptions::new().write(true).open(entry.path())
        {
            let _ = f.write_all(&vec![0u8; meta.len() as usize]);
            let _ = f.sync_all();
        }
    }
}

/// A temporary folder for secrets, zeroed before it is removed.
pub struct SecretDir(TempDir);

impl SecretDir {
    pub fn new(engine: &Engine) -> Result<Self> {
        Ok(Self(engine.temp_dir("secret")?))
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }
}

impl Drop for SecretDir {
    fn drop(&mut self) {
        wipe(self.0.path());
    }
}

impl ConflictMode {
    /// A short sentence for previews.
    pub fn explain(self) -> &'static str {
        match self {
            Self::OverwriteKeepBak => "Existing files that differ are kept as .bak",
            Self::Skip => "Existing files are left as they are",
            Self::AskPerItem => "You are asked about each existing file that differs",
        }
    }
}
