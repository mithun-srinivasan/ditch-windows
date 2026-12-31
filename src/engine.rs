//! Runs modules and stores or reads backups. Shared by the CLI, TUI and demo.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local, Utc};
use tempfile::TempDir;

use crate::config::{Config, ConflictMode, Profile};
use crate::lang::n;
use crate::manifest::{Manifest, ModuleStatus, SCHEMA_VERSION};
use crate::modules::Module;
use crate::restic::{BackupOptions, Progress, Restic, TOOL_TAG};
use crate::restore_files::{Choice, Policy};
use crate::{paths, platform, proc, storage, util};

/// What the engine reports while it works. The command line prints these and
/// the full-screen interface draws them.
#[derive(Debug, Clone)]
pub enum Event {
    /// A module started.
    Started(String),
    /// A module ended.
    Finished(String, State),
    /// A line for the log and for people.
    Message(String),
    /// How far the current files have come.
    Progress(Progress),
}

/// How one module ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Everything worked.
    Done,
    /// It worked, but something was left out.
    Warning,
    /// There was nothing to do.
    Skipped,
    /// It did not work.
    Failed,
}

/// The outcome of restoring or checking one module.
#[derive(Debug, Clone)]
pub struct Outcome {
    /// The module's name.
    pub module: String,
    /// How it ended.
    pub state: State,
    /// What to tell the user, one sentence each.
    pub notes: Vec<String>,
}

/// One line in the list of backups.
#[derive(Debug, Clone)]
pub struct BackupInfo {
    /// See [`crate::paths::new_backup_id`].
    pub id: String,
    /// When it was made, in local time.
    pub time: DateTime<Local>,
    /// The PC it was made on.
    pub hostname: String,
}

/// What restoring one module would do.
#[derive(Debug, Clone, Default)]
pub struct ModulePreview {
    /// The module's name. Filled in by the engine.
    pub name: String,
    /// Why this module cannot be restored, if it cannot.
    pub unavailable: Option<String>,
    /// One line that sums it up, such as `12 fonts`.
    pub details: String,
    /// Files in the backup, for modules that restore files.
    pub files: u64,
    /// Total size of those files.
    pub bytes: u64,
    /// Files already present at the destination.
    pub existing: u64,
    /// Extra lines worth knowing before saying yes.
    pub notes: Vec<String>,
}

/// A backup whose metadata has been restored to a private folder and checked.
pub struct OpenBackup {
    /// The verified record of the backup.
    pub manifest: Manifest,
    /// Holds the unpacked metadata and deletes it when dropped.
    stage: TempDir,
}

impl OpenBackup {
    /// The folder with one module's metadata.
    pub fn module_dir(&self, name: &str) -> PathBuf {
        self.stage.path().join("modules").join(name)
    }
}

/// Receives events. It must be `Send`, because the full-screen interface runs
/// the engine on another thread.
pub type Sink = Box<dyn Fn(Event) + Send>;
/// Asks a person about one file that differs.
pub type Ask = Box<dyn Fn(&Path) -> Choice + Send>;

/// Runs backups and restores. Everything it needs is passed in, so the demo and
/// the tests use the same code as the real program, only with other folders and
/// modules.
pub struct Engine {
    /// The open repository.
    pub restic: Restic,
    /// The user's settings.
    pub config: Config,
    /// Which folders and modules to save.
    pub profile: Profile,
    /// The home folder that saved folders are relative to.
    pub home: PathBuf,
    /// False in the demo: never look at the real user's folders or registry.
    pub real_home: bool,
    /// The modules, in the order they run.
    pub modules: Vec<Box<dyn Module>>,
    /// Where events go.
    pub sink: Sink,
    /// Set when someone is there to answer. Without it, existing files win.
    pub ask: Option<Ask>,
    /// Root for ditch-windows' own files.
    pub data_dir: PathBuf,
}

impl Engine {
    /// Reports a line of text.
    pub fn say(&self, text: impl Into<String>) {
        self.emit(Event::Message(text.into()));
    }

    /// Writes an event to the log and passes it on.
    pub fn emit(&self, event: Event) {
        self.log(&event);
        (self.sink)(event);
    }

    /// The rules for existing files, for one restore.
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
        let prefix = format!("{purpose}-");
        let mut builder = tempfile::Builder::new();
        builder.prefix(&prefix);
        // On Windows, the profile folder is private already.
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
        builder
            .tempdir_in(&root)
            .context("create a temporary folder")
    }

    /// Removes leftovers from a run that was killed or lost power.
    pub fn sweep_temp(&self) {
        /// Younger folders may belong to a copy that is still running.
        const DAY: Duration = Duration::from_secs(24 * 60 * 60);
        let Ok(entries) = fs::read_dir(self.data_dir.join("tmp")) else {
            return;
        };
        for entry in entries.flatten() {
            // Secrets are only needed for moments, but a first backup to the
            // cloud can take days.
            let secret = entry.file_name().to_string_lossy().starts_with("secret-");
            let limit = if secret { DAY } else { 7 * DAY };
            let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| {
                SystemTime::now()
                    .duration_since(t)
                    .is_ok_and(|age| age > limit)
            });
            if old && entry.path().is_dir() {
                if secret {
                    wipe(&entry.path());
                }
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }

    /// The labels for a snapshot. All snapshots of a backup share the `backup`
    /// tag; `kind` tells them apart.
    pub fn tags(&self, id: &str, kind: &str) -> Vec<String> {
        vec![
            format!("backup={id}"),
            format!("kind={kind}"),
            TOOL_TAG.into(),
        ]
    }

    /// Finds a module by name.
    fn module(&self, name: &str) -> Option<&dyn Module> {
        self.modules
            .iter()
            .find(|m| m.name() == name)
            .map(|m| m.as_ref())
    }

    // ---- Backup ------------------------------------------------------------

    /// Makes one backup and returns its record.
    ///
    /// A module that fails does not stop the others. It is recorded as failed
    /// and the backup is marked partial. The backup only exists once the
    /// metadata snapshot at the end is saved, so stopping early never leaves a
    /// half-finished backup in the list.
    pub fn backup(&self, enabled: &[String]) -> Result<Manifest> {
        if enabled.is_empty() {
            bail!("choose at least one thing to back up");
        }
        if let Some(bad) = enabled.iter().find(|n| self.module(n).is_none()) {
            bail!("unknown module \"{bad}\"");
        }
        // Prepare: tidy up, and create the repository on first use.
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
        // Everything below is written to a private folder first.
        let stage = self.temp_dir("backup")?;

        for module in self
            .modules
            .iter()
            .filter(|m| enabled.iter().any(|n| n == m.name()))
        {
            proc::check_cancelled()?;
            let name = module.name();
            self.emit(Event::Started(name.into()));
            // Give the module a folder of its own to write in.
            let dir = stage.path().join("modules").join(name);
            fs::create_dir_all(&dir)?;
            let started = Instant::now();
            let mut status = ModuleStatus {
                name: name.into(),
                ..Default::default()
            };
            // Hash its files right away, so that later damage is noticed.
            let result = module.backup(self, &id, &dir).and_then(|captured| {
                let hashes = util::hash_dir(&dir)?;
                Ok((captured, hashes))
            });
            // Turn the result into a manifest entry.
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

        // Finish the record and store it. This is what makes the backup exist.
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

    /// All backups in the repository, newest first.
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
        // On Linux, people restore and never back up, so tidy up here too.
        self.sweep_temp();
        // Find the metadata snapshot: the newest, an exact id, or a unique
        // start.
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
        // Unpack it, then trust nothing until every hash matches.
        let source = snap
            .paths
            .first()
            .context("the backup record has no path")?;
        let stage = self.temp_dir("open")?;
        let failed = self
            .restic
            .restore(&snap.id, source, stage.path(), &|_| {})?;
        if let Some(problem) = failed.first() {
            bail!("the backup record could not be read completely: {problem}");
        }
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

    /// Restores the selected modules. As with a backup, one failure does not
    /// stop the rest.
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
            let _ = io::copy(&mut io::repeat(0).take(meta.len()), &mut f);
            let _ = f.sync_all();
        }
    }
}

/// A temporary folder for secrets, zeroed before it is removed.
pub struct SecretDir(TempDir);

impl SecretDir {
    /// Creates the folder under the program's own data folder.
    pub fn new(engine: &Engine) -> Result<Self> {
        Ok(Self(engine.temp_dir("secret")?))
    }

    /// Where to put the secrets.
    pub fn path(&self) -> &Path {
        self.0.path()
    }
}

impl Drop for SecretDir {
    /// Zeroes the files. `TempDir` then deletes them.
    fn drop(&mut self) {
        wipe(self.0.path());
    }
}

impl ConflictMode {
    /// A short sentence for previews.
    pub fn explain(self) -> &'static str {
        match self {
            Self::OverwriteKeepBak => n("Existing files that differ are kept as .bak"),
            Self::Skip => n("Existing files are left as they are"),
            Self::AskPerItem => n("You are asked about each existing file that differs"),
        }
    }
}
