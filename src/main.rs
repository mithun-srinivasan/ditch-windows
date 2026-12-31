//! The command line. Each command prints plain text and returns an exit code: 0
//! when everything worked, 3 when something was left out, and 1 when it failed.
//!
//! The texts on the commands and options below are also what `--help` shows.

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use ditch_windows::config::{Config, ConflictMode};
use ditch_windows::engine::{Engine, Event, ModulePreview, OpenBackup, Outcome, State};
use ditch_windows::restic::{self, Restic};
use ditch_windows::restore_files::Choice;
use ditch_windows::util::{count, human_bytes};
use ditch_windows::{demo, modules, paths, proc, storage, tui};

/// Leave Windows for Linux and keep your stuff.
#[derive(Parser)]
#[command(
    version,
    about,
    after_help = "Run without a command to open the full-screen interface.\nSet RESTIC_PASSWORD or RESTIC_PASSWORD_FILE to run without a passphrase prompt."
)]
struct Cli {
    /// What to do. Opens the full-screen interface when missing.
    #[command(subcommand)]
    command: Option<Cmd>,
}

// The backup location, shared by several commands. Not a doc comment, because
// clap could show it in place of each command's own text.
#[allow(clippy::missing_docs_in_private_items)]
#[derive(Args)]
struct Repo {
    /// Use this backup location instead of the configured one
    #[arg(long, value_name = "FOLDER|DRIVE|URL")]
    repo: Option<String>,
}

// All commands. Not a doc comment, for the same reason.
#[allow(clippy::missing_docs_in_private_items)]
#[derive(Subcommand)]
enum Cmd {
    /// Open the full-screen interface
    Tui,
    /// Get restic and choose where backups are stored
    Setup {
        /// Where the backups are
        #[command(flatten)]
        repo: Repo,
        /// Fail instead of downloading restic when it is missing
        #[arg(long)]
        no_download: bool,
    },
    /// Back up this PC
    Backup {
        /// Where the backups are
        #[command(flatten)]
        repo: Repo,
        /// Profile from the config file
        #[arg(long)]
        profile: Option<String>,
        /// Back up only these, for example --only files,wifi
        #[arg(long, value_delimiter = ',', value_name = "MODULES")]
        only: Vec<String>,
        /// Accepted for compatibility; this command never opens a menu
        #[arg(long, hide = true)]
        headless: bool,
    },
    /// List backups, newest first
    List {
        /// Where the backups are
        #[command(flatten)]
        repo: Repo,
    },
    /// Preview a restore; add --apply to carry it out
    Restore {
        /// Backup id, the start of one, or "latest"
        id: Option<String>,
        /// Where the backups are
        #[command(flatten)]
        repo: Repo,
        /// Restore after showing the preview
        #[arg(long)]
        apply: bool,
        /// Do not ask for confirmation
        #[arg(long, short, requires = "apply")]
        yes: bool,
        /// Restore only these, for example --only files,wifi
        #[arg(long, value_delimiter = ',', value_name = "MODULES")]
        only: Vec<String>,
        /// Accepted for compatibility; a restore without --apply is a preview
        #[arg(long, hide = true, conflicts_with = "apply")]
        dry_run: bool,
    },
    /// Check the repository and a backup for damage
    Verify {
        /// Backup id, the start of one, or "latest"
        id: Option<String>,
        /// Where the backups are
        #[command(flatten)]
        repo: Repo,
        /// Also read back all stored data (slow)
        #[arg(long)]
        read_data: bool,
    },
    /// Show or create the config file
    Config {
        /// What to do with the config file
        #[command(subcommand)]
        action: ConfigCmd,
    },
    /// Try everything on made-up data; nothing on this PC is read or changed
    Demo {
        /// Open the full-screen interface
        #[arg(long, short)]
        interactive: bool,
        /// Carry out the restore as well
        #[arg(long)]
        apply: bool,
    },
}

// The commands below `config`. Not a doc comment, for the same reason.
#[allow(clippy::missing_docs_in_private_items)]
#[derive(Subcommand)]
enum ConfigCmd {
    /// Print the settings in use
    Show,
    /// Print where the config file is
    Path,
    /// Write a config file with the default settings
    Init {
        /// Where backups go: a folder, a drive such as E:, or a restic URL
        #[arg(long)]
        repo: String,
    },
}

/// Runs the program and prints an error, with its causes, on one line.
fn main() -> ExitCode {
    // Stop the running step and clean up instead of leaving files behind.
    // A failure here only means Ctrl+C ends the program at once.
    let _ = ctrlc::set_handler(proc::cancel);
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("Error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Exit code for "finished, but something needs your attention".
const PARTIAL: u8 = 3;

/// Carries out a command.
fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        None | Some(Cmd::Tui) => {
            // Drawing and reading keys only works in a terminal, not in a pipe.
            if !(io::stdout().is_terminal() && io::stdin().is_terminal()) {
                bail!(
                    "the full-screen interface needs a terminal; see `ditch-windows --help` for commands"
                );
            }
            tui::run(None)?;
        }
        Some(Cmd::Setup { repo, no_download }) => setup(repo.repo.as_deref(), no_download)?,
        Some(Cmd::Backup {
            repo,
            profile,
            only,
            headless: _,
        }) => return backup(&repo, profile.as_deref(), &only),
        Some(Cmd::List { repo }) => {
            let backups = connect(&repo, None)?.list()?;
            if backups.is_empty() {
                println!("No backups yet. Run `ditch-windows backup` to make one.");
            }
            for b in backups {
                println!(
                    "{}  {}  {}",
                    b.id,
                    b.time.format("%Y-%m-%d %H:%M"),
                    b.hostname
                );
            }
        }
        Some(Cmd::Restore {
            id,
            repo,
            apply,
            yes,
            only,
            dry_run: _,
        }) => {
            let mut engine = connect(&repo, None)?;
            return restore(&mut engine, id.as_deref(), apply, yes, &only);
        }
        Some(Cmd::Verify {
            id,
            repo,
            read_data,
        }) => {
            let engine = connect(&repo, None)?;
            return verify(&engine, id.as_deref(), read_data);
        }
        Some(Cmd::Config { action }) => config(action)?,
        Some(Cmd::Demo { interactive, apply }) => return run_demo(interactive, apply),
    }
    Ok(ExitCode::SUCCESS)
}

/// Prints what the engine reports. Progress is only shown in a terminal, so
/// that log files stay readable.
fn print_event(event: Event) {
    match event {
        Event::Started(name) => println!("{}...", modules::describe(&name).0),
        Event::Message(text) => println!("  {text}"),
        Event::Progress(p) if io::stdout().is_terminal() => {
            print!(
                "\r  {:>3.0}%  {}, {}      ",
                p.fraction * 100.0,
                count(p.files as usize, "file"),
                human_bytes(p.bytes)
            );
            if p.fraction >= 1.0 {
                println!();
            }
            let _ = io::stdout().flush();
        }
        Event::Progress(_) | Event::Finished(..) => {}
    }
}

/// Gets restic and stores the backup location.
fn setup(repo: Option<&str>, no_download: bool) -> Result<()> {
    let path = paths::config_file();
    let mut cfg = Config::load(&path)?;
    let binary = if no_download {
        restic::find(&cfg.restic_path)?
    } else {
        restic::ensure(&cfg.restic_path, &|s| println!("{s}"))?
    };
    println!("restic:   {}", binary.display());
    if repo.is_some() || cfg.repo_url.is_empty() {
        cfg.repo_url = match repo {
            Some(r) => storage::parse(r)?,
            None => paths::default_repo()?.to_string_lossy().into_owned(),
        };
        cfg.save(&path)?;
    }
    println!("Backups:  {}", storage::redact(&cfg.repo_url));
    println!("Config:   {}", path.display());
    if storage::local_path(&cfg.repo_url).is_some_and(paths::on_windows_drive) {
        println!(
            "\nThis location is on the same drive as Windows. It is erased when you\ninstall Linux or reinstall Windows. Use another drive: run `ditch-windows setup --repo E:`."
        );
    }
    println!("\nReady. Run `ditch-windows` to start.");
    Ok(())
}

/// The `config` commands.
fn config(action: ConfigCmd) -> Result<()> {
    let path = paths::config_file();
    match action {
        ConfigCmd::Path => println!("{}", path.display()),
        ConfigCmd::Init { repo } => {
            // Never overwrite settings that someone may have edited.
            if path.exists() {
                bail!(
                    "{} already exists; edit it, or use `setup --repo` to change the location",
                    path.display()
                );
            }
            let cfg = Config {
                repo_url: storage::parse(&repo)?,
                ..Config::default()
            };
            cfg.save(&path)?;
            println!("Wrote {}", path.display());
        }
        ConfigCmd::Show => {
            let cfg = Config::load(&path)?;
            println!("Config:          {}", path.display());
            // A location can contain a password, so show it without.
            let repo = if cfg.repo_url.is_empty() {
                "not set; run `ditch-windows setup`".into()
            } else {
                storage::redact(&cfg.repo_url)
            };
            println!("Backups:         {repo}");
            println!("Existing files:  {}", cfg.conflict_mode.label());
            println!("Default profile: {}", cfg.default_profile);
            for (name, p) in &cfg.profiles {
                println!("  {name}: {}", p.enabled_modules.join(", "));
                println!(
                    "  {:w$}  folders: {}",
                    "",
                    p.include_globs.join(", "),
                    w = name.len()
                );
            }
        }
    }
    Ok(())
}

/// Opens the configured repository, asking for the passphrase if needed.
fn connect(repo: &Repo, profile: Option<&str>) -> Result<Engine> {
    connect_or_create(repo, profile, false)
}

/// Opens the repository, creating it when `create` is set. A new passphrase
/// that was typed has to be typed twice.
fn connect_or_create(repo: &Repo, profile: Option<&str>, create: bool) -> Result<Engine> {
    let mut cfg = Config::load(&paths::config_file())?;
    if let Some(r) = &repo.repo {
        cfg.repo_url = storage::parse(r)?;
    }
    if cfg.repo_url.is_empty() {
        bail!("no backup location yet; run `ditch-windows setup` or pass --repo");
    }
    let binary = restic::ensure(&cfg.restic_path, &|s| println!("{s}"))?;
    let (_, profile) = cfg.profile(profile)?;
    let (password, typed) = passphrase()?;
    let restic = Restic::new(cfg.repo_url.clone(), password.clone(), binary);
    if !restic.exists()? {
        if !create {
            bail!(restic::ResticError::NoRepository(storage::redact(
                &cfg.repo_url
            )));
        }
        println!(
            "Creating a new encrypted repository at {}",
            storage::redact(&cfg.repo_url)
        );
        println!("Without the passphrase, nobody can open the backup, including you.");
        if typed && rpassword::prompt_password("Type the passphrase again: ")? != password {
            bail!("the passphrases do not match; nothing was created");
        }
    }
    Ok(tui::make_engine(
        cfg,
        profile,
        restic,
        Box::new(print_event),
    ))
}

/// Returns the passphrase and whether it was typed.
fn passphrase() -> Result<(String, bool)> {
    if let Some(value) = tui::passphrase_from_env()? {
        return Ok((value, false));
    }
    if !io::stdin().is_terminal() {
        bail!("set RESTIC_PASSWORD or RESTIC_PASSWORD_FILE when running without a terminal");
    }
    let value = rpassword::prompt_password("Backup passphrase: ").context("read the passphrase")?;
    if value.is_empty() {
        bail!("the passphrase cannot be empty");
    }
    Ok((value, true))
}

/// The `backup` command.
fn backup(repo: &Repo, profile: Option<&str>, only: &[String]) -> Result<ExitCode> {
    let engine = connect_or_create(repo, profile, true)?;
    let enabled = if only.is_empty() {
        let mut names = engine.profile.enabled_modules.clone();
        names.retain(|name| modules::savable().contains(&name.as_str()));
        names
    } else {
        only.to_vec()
    };
    backup_with(&engine, &enabled)
}

/// Makes a backup and prints a summary. Shared with the demo.
fn backup_with(engine: &Engine, enabled: &[String]) -> Result<ExitCode> {
    let manifest = engine.backup(enabled)?;
    println!("\nBackup {}", manifest.backup_id);
    for (name, m) in &manifest.modules {
        let (label, text) = match (&m.error, m.warnings.is_empty()) {
            (e, _) if !e.is_empty() => ("FAILED ", e.clone()),
            (_, false) => (
                "partly ",
                format!("{} ({})", m.details, m.warnings.join("; ")),
            ),
            _ => ("saved  ", m.details.clone()),
        };
        println!("  {label} {:<13} {text}", modules::describe(name).0);
    }
    if manifest.partial {
        println!("\nThe backup was saved, but not everything is in it. See the lines above.");
        return Ok(ExitCode::from(PARTIAL));
    }
    Ok(ExitCode::SUCCESS)
}

/// Prints what a restore would do.
fn print_preview(backup: &OpenBackup, previews: &[ModulePreview], selected: &[String]) {
    let m = &backup.manifest;
    println!(
        "Backup {} from {}, {}",
        m.backup_id,
        m.hostname,
        m.started_utc
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M")
    );
    for p in previews.iter().filter(|p| selected.contains(&p.name)) {
        let label = modules::describe(&p.name).0;
        match &p.unavailable {
            Some(why) => println!("  {label:<13} cannot be restored: {why}"),
            None => println!("  {label:<13} {}", p.details),
        }
        if p.existing > 0 {
            println!(
                "  {:<13} {} already here",
                "",
                count(p.existing as usize, "file")
            );
        }
        for note in &p.notes {
            println!("  {:<13} {note}", "");
        }
    }
}

/// The `restore` command: preview, ask, restore.
fn restore(
    engine: &mut Engine,
    id: Option<&str>,
    apply: bool,
    yes: bool,
    only: &[String],
) -> Result<ExitCode> {
    let backup = engine.open(id)?;
    // Everything in the backup, unless --only names some.
    let selected: Vec<String> = if only.is_empty() {
        backup.manifest.modules.keys().cloned().collect()
    } else {
        only.to_vec()
    };
    if let Some(bad) = selected
        .iter()
        .find(|s| !backup.manifest.modules.contains_key(*s))
    {
        bail!("this backup has no \"{bad}\"");
    }
    // Always show the preview, with --apply as well.
    let previews = engine.preview(&backup);
    proc::check_cancelled()?;
    print_preview(&backup, &previews, &selected);
    if !apply {
        println!("\nThis was a preview; nothing was changed. Add --apply to restore.");
        return Ok(ExitCode::SUCCESS);
    }
    println!("\n{}.", engine.config.conflict_mode.explain());
    if !yes && !confirm("Restore now?")? {
        bail!("cancelled; nothing was changed");
    }
    if engine.config.conflict_mode == ConflictMode::AskPerItem && io::stdin().is_terminal() {
        engine.ask = Some(Box::new(ask_about));
    }
    // The preview said what cannot be restored, so leave that out.
    let usable: Vec<String> = previews
        .into_iter()
        .filter(|p| p.unavailable.is_none() && selected.contains(&p.name))
        .map(|p| p.name)
        .collect();
    let outcomes = engine.restore(&backup, &usable)?;
    println!("\nRestore finished");
    let code = print_outcomes(&outcomes, "restored");
    if usable.len() < selected.len() {
        println!("Not everything could be restored. See the preview above.");
        return Ok(ExitCode::from(PARTIAL));
    }
    Ok(code)
}

/// Asks a yes or no question. Anything but yes means no.
fn confirm(question: &str) -> Result<bool> {
    if !io::stdin().is_terminal() {
        bail!("add --yes to restore without a terminal");
    }
    print!("{question} [y/N] ");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(matches!(line.trim().to_lowercase().as_str(), "y" | "yes"))
}

/// Asks what to do with one file. No answer means keep what is there.
fn ask_about(path: &Path) -> Choice {
    loop {
        print!(
            "  {} differs. Restore it and keep yours as .bak? [y]es [n]o [a]ll [s]kip all: ",
            path.display()
        );
        let _ = io::stdout().flush();
        let mut line = String::new();
        match io::stdin().read_line(&mut line) {
            Ok(n) if n > 0 => {}
            _ => return Choice::SkipAll,
        }
        match line.trim().to_lowercase().as_str() {
            "y" | "yes" => return Choice::Replace,
            "n" | "no" => return Choice::Skip,
            "a" | "all" => return Choice::ReplaceAll,
            "s" => return Choice::SkipAll,
            _ => {}
        }
    }
}

/// Prints one line for each module and picks the exit code.
fn print_outcomes(outcomes: &[Outcome], good: &str) -> ExitCode {
    let mut clean = true;
    for o in outcomes {
        let word = match o.state {
            State::Done => good,
            State::Warning => "partly",
            State::Skipped => "skipped",
            State::Failed => "FAILED",
        };
        clean &= matches!(o.state, State::Done | State::Skipped);
        println!(
            "  {word:<9} {:<13} {}",
            modules::describe(&o.module).0,
            o.notes.join("; ")
        );
    }
    if clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(PARTIAL)
    }
}

/// The `verify` command.
fn verify(engine: &Engine, id: Option<&str>, read_data: bool) -> Result<ExitCode> {
    let (id, outcomes) = engine.verify(id, read_data)?;
    println!("\nThe repository is healthy. Backup {id}:");
    Ok(print_outcomes(&outcomes, "intact"))
}

/// The `demo` command: a backup, two changed files, a restore and a check, all
/// in a folder that is deleted afterwards.
fn run_demo(interactive: bool, apply: bool) -> Result<ExitCode> {
    let binary = restic::ensure("", &|s| println!("{s}"))?;
    // Kept only when you name a folder with DITCH_DEMO_DIR.
    let temp = tempfile::Builder::new().prefix("ditch-demo-").tempdir()?;
    let base: PathBuf = demo::base_dir().unwrap_or_else(|| temp.path().to_path_buf());
    if interactive {
        tui::run(Some(tui::Demo { base, binary }))?;
        return Ok(ExitCode::SUCCESS);
    }
    println!("Demo: everything below is made up. Your files are not read or changed.\n");
    let mut engine = demo::engine(&base, binary, Box::new(print_event))?;
    let enabled = engine.profile.enabled_modules.clone();
    backup_with(&engine, &enabled)?;
    println!("\nNow a file is edited and another deleted, then the restore is previewed.\n");
    demo::simulate_edit(&engine.home)?;
    let code = restore(&mut engine, None, apply, apply, &[])?;
    println!();
    verify(&engine, None, true)?;
    Ok(code)
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    /// Doc comments double as help texts, so a misplaced one would show up here.
    #[test]
    fn help_texts_are_the_intended_ones() {
        let cli = Cli::command();
        cli.clone().debug_assert();
        let about = |c: &clap::Command| c.get_about().map(ToString::to_string).unwrap_or_default();
        assert_eq!(about(&cli), env!("CARGO_PKG_DESCRIPTION"));
        let backup = cli.find_subcommand("backup").unwrap();
        assert_eq!(about(backup), "Back up this PC");
        let config = cli.find_subcommand("config").unwrap();
        assert_eq!(about(config), "Show or create the config file");
    }
}
