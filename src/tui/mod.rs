//! The full-screen interface. Slow work runs on a worker thread that owns the
//! engine; this thread only draws and handles keys.

mod view;
mod worker;

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use anyhow::{Context, Result};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, Event as TermEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};

use crate::config::{Config, Profile};
use crate::engine::{BackupInfo, Engine, Event, ModulePreview, Sink, State};
use crate::lang::{self, n, t, tf};
use crate::manifest::Manifest;
use crate::restic::{Progress, Restic};
use crate::restore_files::Choice;
use crate::{demo, modules, paths, proc, storage};

/// What the demo needs to start.
pub struct Demo {
    /// The folder that everything is created in.
    pub base: PathBuf,
    /// The restic program.
    pub binary: PathBuf,
}

/// Builds an engine for the real PC.
pub fn make_engine(config: Config, profile: Profile, restic: Restic, sink: Sink) -> Engine {
    Engine {
        restic,
        config,
        profile,
        home: paths::home_dir().unwrap_or_default(),
        real_home: true,
        modules: modules::all(),
        sink,
        ask: None,
        data_dir: paths::app_dir(),
    }
}

/// The passphrase from `RESTIC_PASSWORD` or `RESTIC_PASSWORD_FILE`, the same
/// variables that restic uses.
pub fn passphrase_from_env() -> Result<Option<String>> {
    if let Some(value) = std::env::var("RESTIC_PASSWORD")
        .ok()
        .filter(|v| !v.is_empty())
    {
        return Ok(Some(value));
    }
    let Some(path) = paths::env_path("RESTIC_PASSWORD_FILE") else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("read the passphrase file {}", path.display()))?;
    Ok(Some(text.trim_end_matches(['\r', '\n']).to_string()))
}

/// The screen being shown. `docs/ARCHITECTURE.md` has a map of how they lead to
/// each other.
#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    /// Choosing where backups go.
    Location,
    /// Typing the passphrase.
    Passphrase {
        /// The first entry, while a new passphrase is typed again.
        first: Option<String>,
        /// True when it is for a repository that does not exist yet.
        new: bool,
    },
    /// The main menu.
    Home,
    /// Choosing what to back up.
    PickBackup,
    /// Choosing which backup to restore.
    Backups,
    /// Looking at a preview and choosing what to restore.
    Restore,
    /// Waiting for a job.
    Busy,
    /// Reading the result of a job.
    Report,
    /// Changing settings.
    Settings,
    /// Reading the help.
    Help,
}

/// An item that can be ticked.
#[derive(Debug, Clone, Default)]
pub struct Pick {
    /// The module's name.
    pub name: String,
    /// Whether it is ticked.
    pub on: bool,
}

/// What the busy screen shows.
#[derive(Debug, Default)]
pub struct Work {
    /// What is being done.
    pub title: String,
    /// Modules and how they ended. `None` means not yet.
    pub steps: Vec<(String, Option<State>)>,
    /// The module that is running.
    pub current: Option<String>,
    /// The latest messages, oldest first.
    pub log: VecDeque<String>,
    /// How far the current files have come.
    pub progress: Option<Progress>,
    /// True once the user asked to stop.
    pub stopping: bool,
}

/// What the report screen shows.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// The headline.
    pub title: String,
    /// Whether everything worked. Decides the color of the headline.
    pub good: bool,
    /// Outcome, module name and text.
    pub lines: Vec<(Option<State>, String, String)>,
    /// A closing line.
    pub hint: String,
}

/// A question that has to be answered before anything else.
pub enum Popup {
    /// Yes or no.
    Confirm {
        /// The question.
        text: String,
        /// What a yes does.
        action: Confirmed,
    },
    /// What to do with one existing file.
    Ask {
        /// The file that differs.
        path: PathBuf,
        /// Where the waiting worker expects the answer.
        reply: Sender<Choice>,
    },
}

/// What happens after a yes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Confirmed {
    /// Start the restore.
    Restore,
    /// Stop the running job.
    Stop,
}

/// Everything the interface knows. Keys and messages change it, and `view`
/// draws it.
pub struct App {
    /// The current screen.
    pub screen: Screen,
    /// The settings, as last saved.
    pub config: Config,
    /// True in the demo, which never writes settings.
    pub demo: bool,
    /// Contents of the text field.
    pub input: String,
    /// A problem with the last input.
    pub error: Option<String>,
    /// Selected row, or how far a text is scrolled.
    pub cursor: usize,
    /// The items to tick, for a backup or a restore.
    pub picks: Vec<Pick>,
    /// All backups, newest first.
    pub backups: Vec<BackupInfo>,
    /// Record of the backup being previewed.
    pub manifest: Option<Manifest>,
    /// What restoring it would do.
    pub previews: Vec<ModulePreview>,
    /// The running job.
    pub work: Work,
    /// The latest result.
    pub report: Report,
    /// The open question, if there is one.
    pub popup: Option<Popup>,
    /// Whether a repository is open.
    pub unlocked: bool,
    /// True on Linux, where people come to restore a backup, not to start one.
    pub arriving: bool,
    /// The location that the user was already warned about.
    warned: String,
    /// Set to end the program.
    quit: bool,
    /// Where work is sent.
    jobs: Sender<worker::Job>,
}

/// The main menu, as name and description. `home_key` relies on the order.
pub const HOME_MENU: [(&str, &str); 6] = [
    (n("Back up"), n("Save this PC to your backup location")),
    (n("Restore"), n("Choose a backup, preview it, put it back")),
    (n("Verify"), n("Check that the newest backup is healthy")),
    (n("Settings"), n("Backup location and restore behavior")),
    (n("Help"), n("Keys and where things are stored")),
    (n("Quit"), ""),
];

/// Shows the interface until the user quits.
pub fn run(demo: Option<Demo>) -> Result<()> {
    let config = if demo.is_some() {
        Config::default()
    } else {
        Config::load(&paths::config_file())?
    };
    lang::set(&config.language);
    let env_pass = if demo.is_some() {
        Some(demo::PASSPHRASE.to_string())
    } else {
        passphrase_from_env()?
    };
    let (job_tx, job_rx) = mpsc::channel();
    let (msg_tx, msg_rx) = mpsc::channel();
    let is_demo = demo.is_some();
    let handle = std::thread::spawn(move || worker::run(demo, &job_rx, &msg_tx));

    // Go straight to the passphrase, or past it, when the location is known.
    let mut app = App::new(config, is_demo, job_tx);
    if is_demo || !app.config.repo_url.is_empty() {
        match env_pass {
            Some(p) => app.unlock(p),
            None => app.go(Screen::Passphrase {
                first: None,
                new: false,
            }),
        }
    }
    let mut terminal = ratatui::try_init().context("open the full-screen interface")?;
    let result = event_loop(&mut terminal, &mut app, &msg_rx);
    ratatui::restore();
    // Let the worker clean up its temporary files before the program ends.
    proc::cancel();
    app.popup = None;
    drop(app);
    drop(msg_rx);
    let _ = handle.join();
    result
}

/// Draw, handle a key, handle messages, repeat. The short wait for a key also
/// sets how quickly progress appears.
fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    messages: &Receiver<worker::Msg>,
) -> Result<()> {
    while !app.quit {
        terminal.draw(|frame| view::draw(frame, app))?;
        if event::poll(Duration::from_millis(80))?
            && let TermEvent::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            app.key(key);
        }
        while let Ok(msg) = messages.try_recv() {
            app.message(msg);
        }
    }
    Ok(())
}

impl App {
    /// Starts by asking for a location. `run` moves on when there is one.
    fn new(config: Config, demo: bool, jobs: Sender<worker::Job>) -> Self {
        let suggestion = paths::default_repo()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            screen: Screen::Location,
            input: suggestion,
            config,
            demo,
            error: None,
            cursor: 0,
            picks: Vec::new(),
            backups: Vec::new(),
            manifest: None,
            previews: Vec::new(),
            work: Work::default(),
            report: Report::default(),
            popup: None,
            unlocked: false,
            arriving: !cfg!(windows),
            warned: String::new(),
            quit: false,
            jobs,
        }
    }

    /// Switches screens and forgets what was typed.
    fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.cursor = 0;
        self.input.clear();
        self.error = None;
    }

    /// Shows the busy screen and hands a job to the worker.
    fn start(&mut self, title: &str, steps: &[String], job: worker::Job) {
        self.work = Work {
            title: title.into(),
            steps: steps.iter().map(|s| (s.clone(), None)).collect(),
            ..Default::default()
        };
        self.go(Screen::Busy);
        proc::reset_cancel();
        if self.jobs.send(job).is_err() {
            self.fail(t("The background worker stopped. Please restart ditch-windows.").into());
        }
    }

    /// Tries to open the repository.
    fn unlock(&mut self, password: String) {
        let config = self.config.clone();
        self.start(
            t("Opening your backups"),
            &[],
            worker::Job::Unlock { config, password },
        );
    }

    /// Shows a problem as a report.
    fn fail(&mut self, text: String) {
        self.report = Report {
            title: t("That did not work").into(),
            good: false,
            lines: vec![(Some(State::Failed), String::new(), text)],
            hint: String::new(),
        };
        self.go(Screen::Report);
    }

    /// Names of the ticked items.
    fn picked(&self) -> Vec<String> {
        self.picks
            .iter()
            .filter(|p| p.on)
            .map(|p| p.name.clone())
            .collect()
    }

    // ---- Messages from the worker ------------------------------------------

    /// Handles an answer or a report from the worker.
    fn message(&mut self, msg: worker::Msg) {
        use worker::Msg;
        match msg {
            Msg::Event(event) => self.progress(event),
            Msg::Ask(path, reply) => self.popup = Some(Popup::Ask { path, reply }),
            Msg::NewRepository if self.arriving => {
                self.ask_location();
                self.error = Some(
                    t("There is no backup here. Is the drive plugged in, and is this the right folder?")
                        .into(),
                );
            }
            Msg::NewRepository => self.go(Screen::Passphrase {
                first: None,
                new: true,
            }),
            Msg::WrongPassphrase => {
                self.go(Screen::Passphrase {
                    first: None,
                    new: false,
                });
                self.error = Some(t("That passphrase does not open this repository.").into());
            }
            Msg::Unlocked(backups) => {
                self.unlocked = true;
                self.backups = backups;
                self.go(Screen::Home);
                // On Linux, people come to restore.
                self.cursor = usize::from(self.arriving);
            }
            Msg::BackedUp(manifest, backups) => {
                self.backups = backups;
                self.report = backup_report(&manifest);
                self.go(Screen::Report);
            }
            Msg::Opened(manifest, previews) => {
                self.picks = previews
                    .iter()
                    .map(|p| Pick {
                        name: p.name.clone(),
                        on: p.unavailable.is_none(),
                    })
                    .collect();
                self.manifest = Some(*manifest);
                self.previews = previews;
                self.go(Screen::Restore);
            }
            Msg::Finished {
                title,
                outcomes,
                hint,
            } => {
                let good = outcomes
                    .iter()
                    .all(|o| matches!(o.state, State::Done | State::Skipped));
                self.report = Report {
                    title: t(title).into(),
                    good,
                    hint,
                    lines: outcomes
                        .into_iter()
                        .map(|o| (Some(o.state), o.module, o.notes.join(". ")))
                        .collect(),
                };
                self.go(Screen::Report);
            }
            Msg::Failed(text) => {
                self.popup = None;
                self.fail(text);
            }
        }
        // A finished job makes a pending "Stop?" question pointless.
        if self.screen != Screen::Busy
            && matches!(
                self.popup,
                Some(Popup::Confirm {
                    action: Confirmed::Stop,
                    ..
                })
            )
        {
            self.popup = None;
        }
    }

    /// Updates the busy screen.
    fn progress(&mut self, event: Event) {
        /// Enough to fill a tall terminal.
        const LOG_LINES: usize = 200;
        match event {
            Event::Started(name) => {
                self.work.progress = None;
                self.work.current = Some(name);
            }
            Event::Finished(name, state) => {
                self.work.progress = None;
                self.work.current = None;
                match self.work.steps.iter_mut().find(|(n, _)| *n == name) {
                    Some(step) => step.1 = Some(state),
                    None => self.work.steps.push((name, Some(state))),
                }
            }
            Event::Message(text) => {
                self.work.log.push_back(text);
                if self.work.log.len() > LOG_LINES {
                    self.work.log.pop_front();
                }
            }
            Event::Progress(p) => self.work.progress = Some(p),
        }
    }

    // ---- Keys --------------------------------------------------------------

    /// Sends a key to the pop-up or the screen it belongs to.
    fn key(&mut self, key: KeyEvent) {
        if self.popup.is_some() {
            self.popup_key(key);
            return;
        }
        let ctrl_c =
            key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
        if self.screen == Screen::Busy {
            if (ctrl_c || matches!(key.code, KeyCode::Esc | KeyCode::Char('q')))
                && !self.work.stopping
            {
                self.popup = Some(Popup::Confirm {
                    text: t("Stop what is running? Steps that already finished are not undone.")
                        .into(),
                    action: Confirmed::Stop,
                });
            }
            return;
        }
        if ctrl_c {
            self.quit = true;
            return;
        }
        match self.screen.clone() {
            Screen::Location => self.location_key(key),
            Screen::Passphrase { first, new } => self.passphrase_key(key, first, new),
            Screen::Home => self.home_key(key),
            Screen::PickBackup | Screen::Restore => self.pick_key(key),
            Screen::Backups => self.backups_key(key),
            Screen::Settings => self.settings_key(key),
            Screen::Report | Screen::Help => match key.code {
                KeyCode::Char('q') => self.quit = true,
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char(' ') => self.leave(),
                KeyCode::Down | KeyCode::Char('j') => self.cursor += 1,
                KeyCode::Up | KeyCode::Char('k') => self.cursor = self.cursor.saturating_sub(1),
                _ => {}
            },
            Screen::Busy => {}
        }
    }

    /// Back to the best starting point.
    fn leave(&mut self) {
        if self.unlocked {
            self.go(Screen::Home);
        } else if self.config.repo_url.is_empty() {
            self.ask_location();
        } else {
            self.go(Screen::Passphrase {
                first: None,
                new: false,
            });
        }
    }

    /// Asks for a location, starting from the current one.
    fn ask_location(&mut self) {
        self.go(Screen::Location);
        self.input = if self.config.repo_url.is_empty() {
            paths::default_repo()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            self.config.repo_url.clone()
        };
    }

    /// Returns true when the key edited the text field.
    fn edit(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('u') if key.modifiers == KeyModifiers::CONTROL => self.input.clear(),
            // AltGr arrives as Ctrl+Alt and types real characters.
            KeyCode::Char(c) if key.modifiers != KeyModifiers::CONTROL => self.input.push(c),
            KeyCode::Backspace => {
                self.input.pop();
            }
            _ => return false,
        }
        self.error = None;
        true
    }

    /// Keys on the location screen. A new location is saved at once.
    fn location_key(&mut self, key: KeyEvent) {
        if self.edit(key) {
            return;
        }
        match key.code {
            KeyCode::Esc if self.unlocked => self.go(Screen::Settings),
            KeyCode::Esc => self.quit = true,
            KeyCode::Enter => match storage::parse(&self.input) {
                Ok(repo)
                    if repo != self.warned
                        && storage::local_path(&repo).is_some_and(paths::on_windows_drive) =>
                {
                    self.error = Some(
                        t("This is on the same drive as Windows and is erased with it. Use another drive, or press enter again to keep it.")
                            .into(),
                    );
                    self.warned = repo;
                }
                Ok(repo) => {
                    let config = Config {
                        repo_url: repo,
                        ..self.config.clone()
                    };
                    match config.save(&paths::config_file()) {
                        Ok(()) => {
                            self.config = config;
                            self.unlocked = false;
                            self.backups.clear();
                            self.go(Screen::Passphrase {
                                first: None,
                                new: false,
                            });
                        }
                        Err(e) => self.error = Some(format!("{e:#}")),
                    }
                }
                Err(e) => self.error = Some(format!("{e:#}")),
            },
            _ => {}
        }
    }

    /// Keys on the passphrase screen. A new passphrase is typed twice.
    fn passphrase_key(&mut self, key: KeyEvent, first: Option<String>, new: bool) {
        if self.edit(key) {
            return;
        }
        match key.code {
            KeyCode::Esc => self.ask_location(),
            KeyCode::Enter if self.input.is_empty() => {
                self.error = Some(t("Type a passphrase first.").into());
            }
            KeyCode::Enter => {
                let typed = std::mem::take(&mut self.input);
                match (new, first) {
                    (false, _) => self.unlock(typed),
                    (true, None) => self.go(Screen::Passphrase {
                        first: Some(typed),
                        new,
                    }),
                    (true, Some(first)) if first == typed => {
                        let config = self.config.clone();
                        self.start(
                            t("Creating your encrypted repository"),
                            &[],
                            worker::Job::Create {
                                config,
                                password: typed,
                            },
                        );
                    }
                    (true, Some(_)) => {
                        self.go(Screen::Passphrase { first: None, new });
                        self.error = Some(t("Those did not match. Type it twice more.").into());
                    }
                }
            }
            _ => {}
        }
    }

    /// Moves through a list, wrapping around at the ends. Returns true when the
    /// key was used.
    fn move_cursor(&mut self, key: KeyCode, len: usize) -> bool {
        let last = len.saturating_sub(1);
        self.cursor = match key {
            KeyCode::Up | KeyCode::Char('k') if self.cursor == 0 => last,
            KeyCode::Up | KeyCode::Char('k') => self.cursor - 1,
            KeyCode::Down | KeyCode::Char('j') if self.cursor >= last => 0,
            KeyCode::Down | KeyCode::Char('j') => self.cursor + 1,
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => return false,
        };
        true
    }

    /// Keys in the main menu: arrows and enter, or a letter.
    fn home_key(&mut self, key: KeyEvent) {
        if self.move_cursor(key.code, HOME_MENU.len()) {
            return;
        }
        // Enter takes the selected row, and a letter jumps to its own.
        let choice = match key.code {
            KeyCode::Enter => self.cursor,
            KeyCode::Char('b') => 0,
            KeyCode::Char('r') => 1,
            KeyCode::Char('v') => 2,
            KeyCode::Char('s') => 3,
            KeyCode::Char('?') => 4,
            KeyCode::Char('q') => 5,
            _ => return,
        };
        match choice {
            0 => {
                // Offer everything that can be saved here, with the profile's
                // choice ticked.
                let enabled = if self.demo {
                    demo::MODULES.map(String::from).to_vec()
                } else {
                    self.config
                        .profile(None)
                        .map(|(_, p)| p.enabled_modules)
                        .unwrap_or_default()
                };
                let all: Vec<String> = if self.demo {
                    enabled.clone()
                } else {
                    modules::savable().iter().map(|s| s.to_string()).collect()
                };
                self.picks = all
                    .into_iter()
                    .map(|name| Pick {
                        on: enabled.contains(&name),
                        name,
                    })
                    .collect();
                self.go(Screen::PickBackup);
            }
            1 => self.go(Screen::Backups),
            2 => {
                let steps: Vec<String> = Vec::new();
                self.start(t("Verifying"), &steps, worker::Job::Verify);
            }
            3 => self.go(Screen::Settings),
            4 => self.go(Screen::Help),
            _ => self.quit = true,
        }
    }

    /// Keys for ticking items. Items that cannot be restored stay off.
    fn pick_key(&mut self, key: KeyEvent) {
        if self.move_cursor(key.code, self.picks.len()) {
            return;
        }
        // Only a restore has items that cannot be chosen.
        let blocked = |app: &Self, i: usize| {
            app.screen == Screen::Restore
                && app.previews.get(i).is_some_and(|p| p.unavailable.is_some())
        };
        match key.code {
            KeyCode::Esc if self.screen == Screen::Restore => self.go(Screen::Backups),
            KeyCode::Esc => self.go(Screen::Home),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char(' ') if !blocked(self, self.cursor) => {
                if let Some(p) = self.picks.get_mut(self.cursor) {
                    p.on = !p.on;
                }
                self.error = None;
            }
            KeyCode::Char('a') => {
                // Tick everything, or clear it when everything is already
                // ticked.
                let on = !(0..self.picks.len()).all(|i| self.picks[i].on || blocked(self, i));
                for i in 0..self.picks.len() {
                    self.picks[i].on = on && !blocked(self, i);
                }
                self.error = None;
            }
            KeyCode::Enter if self.picked().is_empty() => {
                self.error = Some(t("Choose at least one. Space turns an item on or off.").into());
            }
            KeyCode::Enter if self.screen == Screen::Restore => {
                self.popup = Some(Popup::Confirm {
                    text: tf(
                        "Restore to this PC: {} selected. {}. Continue?",
                        &[
                            &self.picked().len(),
                            &t(self.config.conflict_mode.explain()),
                        ],
                    ),
                    action: Confirmed::Restore,
                });
            }
            KeyCode::Enter => {
                let picked = self.picked();
                self.start(
                    t("Backing up"),
                    &picked,
                    worker::Job::Backup(picked.clone()),
                );
            }
            _ => {}
        }
    }

    /// Keys in the list of backups.
    fn backups_key(&mut self, key: KeyEvent) {
        if self.move_cursor(key.code, self.backups.len()) {
            return;
        }
        match key.code {
            KeyCode::Esc => self.go(Screen::Home),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Enter => {
                if let Some(b) = self.backups.get(self.cursor) {
                    let id = b.id.clone();
                    self.start(t("Reading the backup"), &[], worker::Job::Open(id));
                }
            }
            _ => {}
        }
    }

    /// Keys on the settings screen. Changes are saved right away.
    fn settings_key(&mut self, key: KeyEvent) {
        if self.move_cursor(key.code, 5) {
            return;
        }
        match key.code {
            KeyCode::Esc => self.go(Screen::Home),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Enter | KeyCode::Char(' ') => {
                let mut config = self.config.clone();
                match self.cursor {
                    0 if self.demo => {
                        self.error =
                            Some(t("The demo always uses its own temporary location.").into());
                        return;
                    }
                    0 => return self.ask_location(),
                    1 => config.conflict_mode = config.conflict_mode.next(),
                    2 => config.verify_after_backup = !config.verify_after_backup,
                    3 => config.pin_app_versions = !config.pin_app_versions,
                    _ => {
                        config.language = lang::next(&config.language).into();
                        lang::set(&config.language);
                    }
                }
                if !self.demo
                    && let Err(e) = config.save(&paths::config_file())
                {
                    self.error = Some(format!("{e:#}"));
                    return;
                }
                self.config = config.clone();
                let _ = self.jobs.send(worker::Job::Settings(config));
            }
            _ => {}
        }
    }

    /// Answers a pop-up. Any other key leaves it open.
    fn popup_key(&mut self, key: KeyEvent) {
        match self.popup.take() {
            Some(Popup::Confirm { text, action }) => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => match action {
                    Confirmed::Restore => {
                        let picked = self.picked();
                        self.start(
                            t("Restoring"),
                            &picked,
                            worker::Job::Restore(picked.clone()),
                        );
                    }
                    Confirmed::Stop => {
                        self.work.stopping = true;
                        proc::cancel();
                    }
                },
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {}
                _ => self.popup = Some(Popup::Confirm { text, action }),
            },
            Some(Popup::Ask { path, reply }) => {
                // Dropping `reply` unanswered would count as "skip all", so
                // keep it when the key means nothing here.
                let choice = match key.code {
                    KeyCode::Char('y') => Choice::Replace,
                    KeyCode::Char('n') | KeyCode::Esc => Choice::Skip,
                    KeyCode::Char('a') => Choice::ReplaceAll,
                    KeyCode::Char('s') => Choice::SkipAll,
                    _ => {
                        self.popup = Some(Popup::Ask { path, reply });
                        return;
                    }
                };
                let _ = reply.send(choice);
            }
            None => {}
        }
    }
}

/// Turns a finished backup into a report.
fn backup_report(m: &Manifest) -> Report {
    let modules: &BTreeMap<_, _> = &m.modules;
    Report {
        title: if m.partial {
            t("Backed up, with gaps").into()
        } else {
            t("Backed up").into()
        },
        good: !m.partial,
        lines: modules
            .iter()
            .map(|(name, s)| {
                let state = match (s.success, s.warnings.is_empty()) {
                    (false, _) => State::Failed,
                    (true, false) => State::Warning,
                    (true, true) => State::Done,
                };
                let mut text = if s.success {
                    s.details.clone()
                } else {
                    s.error.clone()
                };
                for w in &s.warnings {
                    text.push_str(&format!(". {w}"));
                }
                (Some(state), name.clone(), text)
            })
            .collect(),
        hint: format!("Backup {}", m.backup_id),
    }
}

#[cfg(test)]
mod tests;
