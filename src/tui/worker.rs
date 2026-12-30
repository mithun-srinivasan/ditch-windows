//! Owns the engine and runs one job at a time.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use anyhow::{Context, Result};

use super::Demo;
use crate::config::Config;
use crate::engine::{BackupInfo, Engine, Event, ModulePreview, OpenBackup, Outcome};
use crate::manifest::Manifest;
use crate::restic::{self, Restic, ResticError};
use crate::restore_files::Choice;
use crate::{demo, paths, proc};

pub enum Job {
    Unlock { config: Config, password: String },
    Create { config: Config, password: String },
    Backup(Vec<String>),
    Open(String),
    Restore(Vec<String>),
    Verify,
    Settings(Config),
}

pub enum Msg {
    Event(Event),
    Ask(PathBuf, Sender<Choice>),
    NewRepository,
    WrongPassphrase,
    Unlocked(Vec<BackupInfo>),
    BackedUp(Box<Manifest>, Vec<BackupInfo>),
    Opened(Box<Manifest>, Vec<ModulePreview>),
    Finished {
        title: String,
        outcomes: Vec<Outcome>,
        hint: String,
    },
    Failed(String),
}

struct Worker<'a> {
    demo: Option<Demo>,
    out: &'a Sender<Msg>,
    engine: Option<Engine>,
    opened: Option<OpenBackup>,
}

pub fn run(demo: Option<Demo>, jobs: &Receiver<Job>, out: &Sender<Msg>) {
    let mut worker = Worker {
        demo,
        out,
        engine: None,
        opened: None,
    };
    while let Ok(job) = jobs.recv() {
        let reply = match worker.handle(job) {
            Ok(Some(msg)) => msg,
            Ok(None) => continue,
            Err(e) => match e.downcast_ref::<ResticError>() {
                Some(ResticError::WrongPassphrase) => Msg::WrongPassphrase,
                _ if e.is::<proc::Cancelled>() => {
                    Msg::Failed("Stopped. Steps that had already finished are kept.".into())
                }
                _ => Msg::Failed(format!("{e:#}")),
            },
        };
        if out.send(reply).is_err() {
            break;
        }
    }
}

impl Worker<'_> {
    fn engine(&self) -> Result<&Engine> {
        self.engine.as_ref().context("open your backups first")
    }

    fn connect(&mut self, config: Config, password: String) -> Result<&Engine> {
        self.opened = None;
        let out = self.out.clone();
        let sink = Box::new(move |event| {
            let _ = out.send(Msg::Event(event));
        });
        let mut engine = if let Some(d) = &self.demo {
            demo::engine(&d.base, d.binary.clone(), sink)?
        } else {
            let binary = restic::ensure(&config.restic_path, &|s| {
                let _ = self.out.send(Msg::Event(Event::Message(s)));
            })?;
            let (_, profile) = config.profile(None)?;
            let restic = Restic::new(config.repo_url.clone(), password, binary);
            super::make_engine(config, profile, restic, sink)
        };
        let out = self.out.clone();
        engine.ask = Some(Box::new(move |path: &Path| {
            let (tx, rx) = mpsc::channel();
            if out.send(Msg::Ask(path.to_path_buf(), tx)).is_err() {
                return Choice::SkipAll;
            }
            rx.recv().unwrap_or(Choice::SkipAll)
        }));
        Ok(self.engine.insert(engine))
    }

    fn handle(&mut self, job: Job) -> Result<Option<Msg>> {
        let reply = match job {
            Job::Unlock { config, password } => {
                let is_demo = self.demo.is_some();
                let engine = self.connect(config, password)?;
                if !engine.restic.exists()? {
                    if !is_demo {
                        return Ok(Some(Msg::NewRepository));
                    }
                    engine.restic.init()?;
                }
                Msg::Unlocked(engine.list()?)
            }
            Job::Create { config, password } => {
                let engine = self.connect(config, password)?;
                engine.restic.init()?;
                Msg::Unlocked(engine.list()?)
            }
            Job::Backup(names) => {
                let engine = self.engine()?;
                let manifest = engine.backup(&names)?;
                if self.demo.is_some() {
                    demo::simulate_edit(&engine.home)?;
                }
                Msg::BackedUp(Box::new(manifest), engine.list()?)
            }
            Job::Open(id) => {
                self.opened = None;
                let engine = self.engine()?;
                let backup = engine.open(Some(&id))?;
                engine.say("Comparing with this PC");
                let previews = engine.preview(&backup);
                proc::check_cancelled()?;
                let manifest = backup.manifest.clone();
                self.opened = Some(backup);
                Msg::Opened(Box::new(manifest), previews)
            }
            Job::Restore(names) => {
                // Modules may move files out of the opened backup, so it is
                // used once and opened again next time.
                let backup = self.opened.take().context("choose a backup first")?;
                let outcomes = self.engine()?.restore(&backup, &names)?;
                Msg::Finished {
                    title: "Restore finished".into(),
                    outcomes,
                    hint: format!(
                        "Checklists and the log are in {}",
                        self.engine()?.data_dir.display()
                    ),
                }
            }
            Job::Verify => {
                let (id, outcomes) = self.engine()?.verify(None, false)?;
                Msg::Finished {
                    title: "Your backups are healthy".into(),
                    outcomes,
                    hint: format!(
                        "Checked backup {id}. To read back every byte, run ditch-windows verify --read-data"
                    ),
                }
            }
            Job::Settings(config) => {
                if let Some(engine) = &mut self.engine {
                    engine.config = Config {
                        repo_url: engine.config.repo_url.clone(),
                        ..config
                    };
                }
                return Ok(None);
            }
        };
        Ok(Some(reply))
    }
}

// Shown in Help.
pub fn data_dir() -> PathBuf {
    paths::app_dir()
}
