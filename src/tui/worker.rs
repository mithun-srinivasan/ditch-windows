//! Owns the engine and runs one job at a time.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use anyhow::{Context, Result};

use super::Demo;
use crate::config::Config;
use crate::engine::{BackupInfo, Engine, Event, ModulePreview, OpenBackup, Outcome, State};
use crate::lang::n;
use crate::manifest::Manifest;
use crate::restic::{self, Restic, ResticError};
use crate::restore_files::Choice;
use crate::{demo, proc};

/// Work the interface can ask for. Each job is answered with one message,
/// except `Settings`, which needs no answer.
pub enum Job {
    /// Open the repository. Answered with `Unlocked`, `NewRepository` or
    /// `WrongPassphrase`.
    Unlock {
        /// Settings to use, including the location.
        config: Config,
        /// The passphrase to try.
        password: String,
    },
    /// Create a repository and open it.
    Create {
        /// Settings to use, including the location.
        config: Config,
        /// The passphrase of the new repository.
        password: String,
    },
    /// Back up these modules.
    Backup(Vec<String>),
    /// Open a backup by id and preview it.
    Open(String),
    /// Restore these modules from the opened backup.
    Restore(Vec<String>),
    /// Check the repository and the newest backup.
    Verify,
    /// Use these settings from now on.
    Settings(Config),
}

/// What the worker tells the interface.
pub enum Msg {
    /// Something happened in the engine.
    Event(Event),
    /// A file differs. The worker waits until the answer is sent back.
    Ask(PathBuf, Sender<Choice>),
    /// There is no repository yet, so a new passphrase is needed.
    NewRepository,
    /// The passphrase does not open the repository.
    WrongPassphrase,
    /// The repository is open, and these are its backups.
    Unlocked(Vec<BackupInfo>),
    /// A backup finished. Comes with the updated list.
    BackedUp(Box<Manifest>, Vec<BackupInfo>),
    /// A backup is open and this is what restoring it would do.
    Opened(Box<Manifest>, Vec<ModulePreview>),
    /// A restore or a check finished.
    Finished {
        /// Headline of the report.
        title: &'static str,
        /// How each module went.
        outcomes: Vec<Outcome>,
        /// A closing line that says where to look next.
        hint: String,
    },
    /// The job did not work, and this is why.
    Failed(String),
}

/// State that lasts from one job to the next.
struct Worker<'a> {
    /// Set when running the demo.
    demo: Option<Demo>,
    /// Where answers go.
    out: &'a Sender<Msg>,
    /// Set once a repository was opened.
    engine: Option<Engine>,
    /// The backup being previewed.
    opened: Option<OpenBackup>,
}

/// Handles jobs until the interface goes away.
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
    /// The engine, or an error when nothing is open yet.
    fn engine(&self) -> Result<&Engine> {
        self.engine.as_ref().context("open your backups first")
    }

    /// Builds the engine for a location and passphrase. It does not contact the
    /// repository yet.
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
        // The engine runs on this thread and the answer is typed on the other
        // one, so send a one-time channel along with the question.
        engine.ask = Some(Box::new(move |path: &Path| {
            let (tx, rx) = mpsc::channel();
            if out.send(Msg::Ask(path.to_path_buf(), tx)).is_err() {
                return Choice::SkipAll;
            }
            rx.recv().unwrap_or(Choice::SkipAll)
        }));
        Ok(self.engine.insert(engine))
    }

    /// Carries out one job. `None` means there is nothing to report.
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
                // Give the following restore something to show.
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
                    title: n("Restore finished"),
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
                    title: verify_title(&outcomes),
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

/// The headline after a check. It must not promise more than was found.
pub fn verify_title(outcomes: &[Outcome]) -> &'static str {
    if outcomes.iter().any(|o| o.state == State::Failed) {
        n("Part of your newest backup cannot be restored")
    } else {
        n("Your backups are healthy")
    }
}
