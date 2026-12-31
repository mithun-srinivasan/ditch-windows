//! Drives the restic executable: finding it, installing it, running it.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use chrono::DateTime;
use serde::Deserialize;
use serde_json::Value;

use crate::{paths, proc, storage, util};

/// Marks every snapshot made by this program, so other backups in the same
/// repository are never listed or touched.
pub const TOOL_TAG: &str = "tool=ditch-windows";
/// The restic release that is downloaded when none is installed.
const VERSION: &str = "0.19.1";
/// Published by the restic project for `restic_0.19.1_windows_amd64.zip`.
const WINDOWS_AMD64_SHA256: &str =
    "da948ad707ed690426473aaba2046cd61f8f90f6f0e7dab6be0d5796531de67d";
/// The same for `restic_0.19.1_linux_amd64.bz2`.
const LINUX_AMD64_SHA256: &str = "f415415624dcc452f2a02b8c33641791a8c6d6d3b65bbb3543fcf9a25151585c";
/// The same for `restic_0.19.1_linux_arm64.bz2`.
const LINUX_ARM64_SHA256: &str = "a5f64aaab53d51e311fa3829124c5b703f2d14cf187d8640b6be3b2b49376465";
/// Older releases lack the exit codes and options used here.
const MINIMUM: (u32, u32) = (0, 19);

/// Problems that callers handle in their own way instead of just showing them.
#[derive(Debug, thiserror::Error)]
pub enum ResticError {
    /// restic exit code 12.
    #[error("that passphrase does not open this repository")]
    WrongPassphrase,
    /// restic exit code 10. Holds the location, without credentials.
    #[error("there is no backup repository at {0} yet")]
    NoRepository(String),
    /// No restic that is new enough was found.
    #[error("restic is not installed; run `ditch-windows setup`")]
    NotInstalled,
}

/// One repository together with the passphrase that opens it.
#[derive(Debug, Clone)]
pub struct Restic {
    /// Location in restic's syntax.
    pub repo: String,
    /// The restic program to run.
    pub binary: PathBuf,
    /// Handed to restic through its environment, never on the command line,
    /// where other programs could read it.
    password: String,
}

/// A snapshot as listed by `restic snapshots --json`.
#[derive(Debug, Clone, Deserialize)]
pub struct Snapshot {
    /// restic's own id for it.
    pub id: String,
    /// When it was made.
    pub time: DateTime<chrono::FixedOffset>,
    /// The PC it was made on.
    #[serde(default)]
    pub hostname: String,
    /// The folders it holds, as they were called on that PC.
    #[serde(default, deserialize_with = "util::null_default")]
    pub paths: Vec<String>,
    /// Labels such as `backup=20261230T181500Z-a1b2c3`.
    #[serde(default, deserialize_with = "util::null_default")]
    pub tags: Vec<String>,
}

impl Snapshot {
    /// The value of a `key=value` tag.
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags
            .iter()
            .find_map(|t| t.strip_prefix(key)?.strip_prefix('='))
    }
}

/// How far a backup or restore has come.
#[derive(Debug, Clone, Default)]
pub struct Progress {
    /// 0.0 to 1.0.
    pub fraction: f64,
    /// Files finished so far.
    pub files: u64,
    /// Bytes finished so far.
    pub bytes: u64,
}

/// What `restic backup` reported at the end.
#[derive(Debug, Default)]
pub struct BackupResult {
    /// Id of the new snapshot.
    pub snapshot: String,
    /// Files in the snapshot.
    pub files: u64,
    /// Their total size.
    pub bytes: u64,
    /// Files restic could not read, for example because they were locked.
    pub unreadable: Vec<String>,
}

/// Settings for one call to [`Restic::backup`].
pub struct BackupOptions<'a> {
    /// Labels to put on the snapshot.
    pub tags: Vec<String>,
    /// restic patterns for what to leave out.
    pub excludes: &'a [String],
    /// Read from a Windows shadow copy, which includes files that other
    /// programs have open. Needs administrator rights.
    pub vss: bool,
}

/// Called a few times a second while restic works.
type OnProgress<'a> = &'a dyn Fn(Progress);

impl Restic {
    /// Does not contact the repository. Use [`Restic::exists`] for that.
    pub fn new(repo: String, password: String, binary: PathBuf) -> Self {
        Self {
            repo,
            binary,
            password,
        }
    }

    /// Prepares restic with the repository and passphrase set, and without
    /// inherited variables that could point it elsewhere.
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.binary);
        cmd.args(args)
            .env("RESTIC_REPOSITORY", &self.repo)
            .env("RESTIC_PASSWORD", &self.password)
            .env("RESTIC_PROGRESS_FPS", "4")
            .env_remove("RESTIC_PASSWORD_FILE")
            .env_remove("RESTIC_PASSWORD_COMMAND")
            .env_remove("RESTIC_REPOSITORY_FILE");
        cmd
    }

    /// Runs restic, retrying once if a crashed run left a stale lock behind.
    /// `unlock` only removes locks whose process is gone.
    fn run(&self, args: &[&str], mut on_line: impl FnMut(&str) -> bool) -> Result<proc::Output> {
        /// restic's exit code for a repository that is in use.
        const LOCKED: i32 = 11;
        let out = proc::run(&mut self.command(args), &mut on_line)?;
        if out.code != LOCKED {
            return Ok(out);
        }
        proc::run(&mut self.command(&["unlock"]), |_| false)?;
        proc::run(&mut self.command(args), &mut on_line)
    }

    /// Translates restic's documented exit codes into messages for people.
    fn check(&self, out: &proc::Output, what: &str) -> Result<()> {
        match out.code {
            0 => Ok(()),
            10 => Err(ResticError::NoRepository(storage::redact(&self.repo)).into()),
            12 => Err(ResticError::WrongPassphrase.into()),
            11 => bail!("another backup is using this repository; try again when it finishes"),
            _ => {
                let errors = error_messages(&out.stderr);
                let text = errors.last().cloned().unwrap_or_else(|| out.message());
                bail!("could not {what}: {text}")
            }
        }
    }

    /// Opens the repository with the passphrase. `Ok(false)` means none exists.
    /// Anything else, such as a network failure, is an error, so a repository
    /// is never created over one that merely could not be reached.
    pub fn exists(&self) -> Result<bool> {
        let out = self.run(&["cat", "config"], |_| false)?;
        if out.code == 10 {
            return Ok(false);
        }
        self.check(&out, "open the repository")?;
        Ok(true)
    }

    /// Creates a new, empty repository.
    pub fn init(&self) -> Result<()> {
        let out = self.run(&["init"], |_| true)?;
        self.check(&out, "create the repository")
    }

    /// Saves folders as one snapshot.
    ///
    /// Files that cannot be read do not fail the backup. They are returned in
    /// [`BackupResult::unreadable`].
    pub fn backup(
        &self,
        sources: &[PathBuf],
        opts: &BackupOptions,
        progress: OnProgress,
    ) -> Result<BackupResult> {
        let mut args = vec!["backup", "--json"];
        for tag in &opts.tags {
            args.extend(["--tag", tag]);
        }
        for ex in opts.excludes {
            args.extend(["--exclude", ex]);
        }
        if cfg!(windows) {
            // Cloud-only files would otherwise be downloaded one by one.
            args.push("--exclude-cloud-files");
            if opts.vss {
                args.push("--use-fs-snapshot");
            }
        }
        args.push("--");
        let sources: Vec<_> = sources.iter().map(|p| p.to_string_lossy()).collect();
        args.extend(sources.iter().map(|s| s.as_ref()));

        // restic prints one JSON object per line: many `status` lines, then one
        // `summary`.
        let mut result = BackupResult::default();
        let out = self.run(&args, |line| {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                return false;
            };
            let num = |k: &str| v[k].as_u64().unwrap_or(0);
            match v["message_type"].as_str() {
                Some("status") => progress(Progress {
                    fraction: v["percent_done"].as_f64().unwrap_or(0.0),
                    files: num("files_done"),
                    bytes: num("bytes_done"),
                }),
                Some("summary") => {
                    result.snapshot = v["snapshot_id"].as_str().unwrap_or_default().into();
                    result.files = num("total_files_processed");
                    result.bytes = num("total_bytes_processed");
                }
                _ => {}
            }
            false
        })?;
        // Exit code 3: the snapshot was saved, but some files were unreadable.
        if out.code == 3 && !result.snapshot.is_empty() {
            result.unreadable = error_messages(&out.stderr);
            if result.unreadable.is_empty() {
                result
                    .unreadable
                    .push("some files could not be read".into());
            }
            return Ok(result);
        }
        self.check(&out, "save the backup")?;
        if result.snapshot.is_empty() {
            bail!("restic finished without reporting a snapshot");
        }
        Ok(result)
    }

    /// Restores the folder `source` (its original path) from a snapshot so
    /// that its contents land directly in `target`.
    ///
    /// Returns one line for each file that failed, starting with its path. Such
    /// a file is not in `target`, because restic may leave half of it behind.
    pub fn restore(
        &self,
        snapshot: &str,
        source: &str,
        target: &Path,
        progress: OnProgress,
    ) -> Result<Vec<String>> {
        // `snapshot:folder` makes restic restore the contents of that folder,
        // not the whole path that leads to it.
        let what = match snapshot_path(source).as_str() {
            "" => snapshot.to_string(),
            path => format!("{snapshot}:{path}"),
        };
        let target_dir = target;
        let target = target.to_string_lossy();
        let args = ["restore", "--json", &what, "--target", &target];
        let out = self.run(&args, |line| {
            if let Ok(v) = serde_json::from_str::<Value>(line)
                && v["message_type"] == "status"
            {
                progress(Progress {
                    fraction: v["percent_done"].as_f64().unwrap_or(0.0),
                    files: v["files_restored"].as_u64().unwrap_or(0),
                    bytes: v["bytes_restored"].as_u64().unwrap_or(0),
                });
            }
            false
        })?;
        let mut failed = Vec::new();
        if !out.ok() {
            let Some(problems) = failed_items(&out.stderr) else {
                self.check(&out, "restore from the backup")?;
                bail!("could not restore from the backup");
            };
            for (item, problem) in problems {
                remove_incomplete(target_dir, &item)?;
                failed.push(util::truncate(&format!("{item}: {problem}"), 400));
            }
        }
        #[cfg(windows)]
        reset_permissions(target_dir)?;
        #[cfg(unix)]
        if storage::is_windows_path(source) {
            normal_permissions(target_dir)?;
        }
        Ok(failed)
    }

    /// The folder a single-folder snapshot was made from.
    pub fn source_of(&self, snapshot: &str) -> Result<String> {
        let out = self.run(&["snapshots", "--json", snapshot], |_| true)?;
        self.check(&out, "find the snapshot")?;
        serde_json::from_str::<Vec<Snapshot>>(&out.stdout)
            .context("read the snapshot")?
            .into_iter()
            .next()
            .and_then(|s| s.paths.into_iter().next())
            .context("the snapshot has no source folder")
    }

    /// Snapshots that carry every one of `tags`, newest first.
    pub fn snapshots(&self, tags: &[&str]) -> Result<Vec<Snapshot>> {
        // One comma-separated list means AND; repeated --tag flags mean OR.
        let joined = tags.join(",");
        let out = self.run(&["snapshots", "--json", "--tag", &joined], |_| true)?;
        self.check(&out, "list backups")?;
        let mut snaps: Vec<Snapshot> = serde_json::from_str::<Option<_>>(&out.stdout)
            .context("read the backup list")?
            .unwrap_or_default();
        snaps.retain(|s| tags.iter().all(|t| s.tags.iter().any(|have| have == t)));
        snaps.sort_by_key(|s| std::cmp::Reverse(s.time));
        Ok(snaps)
    }

    /// Calls `each(path, size)` for every file in a snapshot.
    pub fn list_files(&self, snapshot: &str, mut each: impl FnMut(&str, u64)) -> Result<()> {
        /// The parts of an `ls` line that matter here.
        #[derive(Deserialize)]
        struct Node {
            /// Full path inside the snapshot.
            #[serde(default)]
            path: String,
            /// `file`, `dir` or `symlink`.
            #[serde(default, rename = "type")]
            kind: String,
            /// Size in bytes. Zero for folders.
            #[serde(default)]
            size: u64,
        }
        let out = self.run(&["ls", "--json", snapshot], |line| {
            if let Ok(node) = serde_json::from_str::<Node>(line)
                && node.kind == "file"
            {
                each(&node.path, node.size);
            }
            false
        })?;
        self.check(&out, "list the files in the backup")
    }

    /// Checks the repository's structure, and with `read_data` every stored
    /// byte as well.
    pub fn verify(&self, read_data: bool) -> Result<()> {
        let args: &[&str] = if read_data {
            &["check", "--read-data"]
        } else {
            &["check"]
        };
        let out = self.run(args, |_| false)?;
        self.check(&out, "verify the repository")
    }
}

/// restic brings back the owner and permissions from the old PC. The old
/// account does not exist after a reinstall, so give everything in this private
/// staging folder the normal permissions of the current user instead.
#[cfg(windows)]
fn reset_permissions(dir: &Path) -> Result<()> {
    let icacls = |args: &[&str]| {
        proc::run(
            proc::system_tool("icacls")
                .arg(dir)
                .args(args)
                .args(["/T", "/C", "/Q"]),
            |_| false,
        )
    };
    if crate::platform::is_elevated() {
        icacls(&["/setowner", &crate::platform::username()])?;
    }
    // Files that stay unreadable are reported one by one when they are moved.
    icacls(&["/reset"])?;
    Ok(())
}

/// Changes the permissions of one file or folder.
#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .with_context(|| format!("set the permissions of {}", path.display()))
}

/// Windows has no Unix permissions, so restic records that everyone may write.
/// Give files from Windows the usual ones: only you may change them.
#[cfg(unix)]
fn normal_permissions(dir: &Path) -> Result<()> {
    for entry in walkdir::WalkDir::new(dir).min_depth(1) {
        let entry = entry?;
        let kind = entry.file_type();
        if kind.is_dir() {
            set_mode(entry.path(), 0o755)?;
        } else if kind.is_file() {
            set_mode(entry.path(), 0o644)?;
        }
    }
    Ok(())
}

/// The path restic uses inside a snapshot: `C:\Users\me` → `/C/Users/me`.
pub fn snapshot_path(source: &str) -> String {
    let path = source.trim_start_matches(r"\\?\");
    // restic keeps `\\server\share` as the name of a single folder.
    if let Some(rest) = path.strip_prefix(r"\\") {
        let mut parts = rest.splitn(3, '\\');
        let mut next = || parts.next().unwrap_or_default();
        let (server, share, folder) = (next(), next(), next().replace('\\', "/"));
        let path = format!(r"/\\{server}\{share}/{folder}");
        return path.trim_end_matches('/').to_string();
    }
    let path = path.replace('\\', "/");
    // `C:/Users` becomes `/C/Users`.
    let path = match path.as_bytes() {
        [drive, b':', ..] if drive.is_ascii_alphabetic() => {
            format!("/{}{}", &path[..1], &path[2..])
        }
        _ => path,
    };
    path.trim_end_matches('/').to_string()
}

/// The files that a restore could not bring back, with the reason. `None` when
/// restic gave up early, so that nothing is known about the rest.
fn failed_items(stderr: &str) -> Option<BTreeMap<String, String>> {
    let lines: Vec<Value> = stderr
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    // restic's last words after it has tried every file.
    let finished = lines.iter().any(|v| {
        v["message"]
            .as_str()
            .is_some_and(|m| m.trim_start_matches("Fatal: ").starts_with("There were "))
    });
    if !finished {
        return None;
    }
    let mut items = BTreeMap::new();
    for v in &lines {
        let Some(problem) = v["error"]["message"].as_str() else {
            continue;
        };
        // Timestamps cannot always be set on Windows. The contents are fine, so
        // that alone is not a failure.
        if problem.contains("failed to restore timestamp of") {
            continue;
        }
        items
            .entry(v["item"].as_str().unwrap_or_default().to_string())
            .or_insert_with(|| problem.to_string());
    }
    Some(items)
}

/// Deletes what restic left of a file that it could not finish, so that it is
/// never mistaken for the real one. Folders stay: their other files are fine.
fn remove_incomplete(dir: &Path, item: &str) -> Result<()> {
    let rel = item.trim_start_matches(['/', '\\']);
    if rel.is_empty() {
        return Ok(());
    }
    let path = util::safe_join(dir, rel)?;
    if path.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
        fs::remove_file(&path).with_context(|| format!("remove the incomplete {rel}"))?;
    }
    Ok(())
}

/// Reads restic's JSON error stream, falling back to plain lines.
fn error_messages(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| match serde_json::from_str::<Value>(line) {
            Ok(v) => {
                let text = v["error"]["message"]
                    .as_str()
                    .or_else(|| v["message"].as_str())
                    .unwrap_or(line);
                match v["item"]
                    .as_str()
                    .filter(|i| !i.is_empty() && !text.contains(i))
                {
                    Some(item) => format!("{item}: {text}"),
                    None => text.to_string(),
                }
            }
            Err(_) => line.to_string(),
        })
        .map(|l| util::truncate(&l, 400))
        .collect()
}

// ---- Finding and installing restic ----------------------------------------

/// File name of the restic program on this system.
fn exe_name() -> &'static str {
    if cfg!(windows) {
        "restic.exe"
    } else {
        "restic"
    }
}

/// Where a downloaded restic is kept.
pub fn managed_binary() -> PathBuf {
    paths::app_dir().join("bin").join(exe_name())
}

/// Finds a usable restic. An explicit choice must work; otherwise the managed
/// copy, PATH, and the usual install folders are tried in turn.
pub fn find(explicit: &str) -> Result<PathBuf> {
    let chosen = (!explicit.is_empty())
        .then(|| PathBuf::from(explicit))
        .or_else(|| paths::env_path("DITCH_RESTIC_BINARY"));
    if let Some(path) = chosen {
        return match version_of(&path) {
            Some(v) if v >= MINIMUM => Ok(path),
            Some(v) => bail!(
                "{} is restic {}.{}, but {}.{} or newer is needed",
                path.display(),
                v.0,
                v.1,
                MINIMUM.0,
                MINIMUM.1
            ),
            None => bail!("{} is not a working restic", path.display()),
        };
    }
    let mut candidates = vec![managed_binary()];
    candidates.extend(proc::which("restic"));
    if let Some(local) = paths::env_path("LOCALAPPDATA") {
        candidates.push(local.join(r"Microsoft\WinGet\Links\restic.exe"));
    }
    if let Some(home) = paths::env_path("USERPROFILE") {
        candidates.push(home.join(r"scoop\shims\restic.exe"));
    }
    candidates
        .into_iter()
        .find(|p| p.is_file() && version_of(p).is_some_and(|v| v >= MINIMUM))
        .ok_or_else(|| ResticError::NotInstalled.into())
}

/// Asks a program for its version. `None` when it does not run or is not
/// restic.
fn version_of(binary: &Path) -> Option<(u32, u32)> {
    let out = proc::run(Command::new(binary).arg("version"), |_| true).ok()?;
    parse_version(&out.stdout)
}

/// Major and minor version from the output of `restic version`.
fn parse_version(text: &str) -> Option<(u32, u32)> {
    let version = text
        .trim()
        .strip_prefix("restic ")?
        .split_whitespace()
        .next()?;
    let mut parts = version.split(['.', '-']).map(|p| p.parse().ok());
    Some((parts.next()??, parts.next()??))
}

/// Returns a usable restic, downloading a verified copy when none is found.
pub fn ensure(explicit: &str, status: &dyn Fn(String)) -> Result<PathBuf> {
    match find(explicit) {
        Err(e) if matches!(e.downcast_ref(), Some(ResticError::NotInstalled)) => install(status),
        other => other,
    }
}

/// Downloads the pinned restic and installs it only when its checksum matches
/// the one built into this program.
fn install(status: &dyn Fn(String)) -> Result<PathBuf> {
    let (build, checksum) = match (std::env::consts::OS, std::env::consts::ARCH) {
        // restic has no Windows ARM build; Windows 11 runs the x64 one.
        ("windows", _) => ("windows_amd64.zip", WINDOWS_AMD64_SHA256),
        // Many distributions package a restic that is too old.
        ("linux", "x86_64") => ("linux_amd64.bz2", LINUX_AMD64_SHA256),
        ("linux", "aarch64") => ("linux_arm64.bz2", LINUX_ARM64_SHA256),
        _ => bail!(
            "install restic {}.{} or newer with your package manager",
            MINIMUM.0,
            MINIMUM.1
        ),
    };
    let asset = format!("restic_{VERSION}_{build}");
    let url = format!("https://github.com/restic/restic/releases/download/v{VERSION}/{asset}");
    status(format!("Downloading restic {VERSION}"));
    let dir = tempfile::tempdir()?;
    let archive = dir.path().join(&asset);
    // curl has shipped with Windows since 2018.
    let out = proc::run(
        proc::system_tool("curl")
            .args(["--fail", "--silent", "--show-error", "--location"])
            .args([
                "--proto",
                "=https",
                "--retry",
                "3",
                "--connect-timeout",
                "20",
            ])
            .arg("--output")
            .arg(&archive)
            .arg(&url),
        |_| false,
    )?;
    if !out.ok() {
        bail!("could not download restic: {}", out.message());
    }
    let data = fs::read(&archive)?;
    if util::sha256(&data) != checksum {
        bail!("the restic download does not match its published checksum, so it was not installed");
    }
    let binary = if build.ends_with(".zip") {
        unpack(&data)?
    } else {
        // Every distribution has bzip2. It replaces the file by the program.
        let out = proc::run(Command::new("bzip2").arg("-d").arg(&archive), |_| false)
            .context("install bzip2 to unpack restic")?;
        if !out.ok() {
            bail!("could not unpack restic: {}", out.message());
        }
        fs::read(archive.with_extension(""))?
    };
    let target = managed_binary();
    util::write_atomic(&target, &binary)?;
    #[cfg(unix)]
    set_mode(&target, 0o755)?;
    status(format!(
        "Checksum verified, installed to {}",
        target.display()
    ));
    version_of(&target)
        .map(|_| target)
        .ok_or_else(|| anyhow!("the downloaded restic does not start"))
}

/// Takes the program out of the downloaded zip, in memory.
fn unpack(data: &[u8]) -> Result<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).context("open the restic archive")?;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i)?;
        if file.name()?.ends_with(".exe") {
            let mut out = Vec::new();
            file.read_to_end(&mut out)?;
            return Ok(out);
        }
    }
    bail!("the restic archive has no program in it")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_windows_paths() {
        assert_eq!(snapshot_path(r"C:\Users\me\Docs"), "/C/Users/me/Docs");
        assert_eq!(snapshot_path(r"D:\"), "/D");
        assert_eq!(snapshot_path("/home/me/"), "/home/me");
        assert_eq!(
            snapshot_path(r"\\nas\home\Docs\work"),
            r"/\\nas\home/Docs/work"
        );
        assert_eq!(snapshot_path(r"\\nas\home"), r"/\\nas\home");
    }

    #[test]
    fn tells_failed_files_from_harmless_problems() {
        let error = |item: &str, text: &str| {
            let item = item.replace('\\', r"\\");
            format!(
                r#"{{"message_type":"error","error":{{"message":"{text}"}},"during":"restore","item":"{item}"}}"#
            )
        };
        let end =
            r#"{"message_type":"exit_error","code":1,"message":"Fatal: There were 3 errors"}"#;
        let text = [
            error("/sub", "failed to restore timestamp of '/x/sub': denied"),
            error(
                "/timestamp.txt",
                "open /x/timestamp.txt: file name too long",
            ),
            error("/timestamp.txt", "a second problem with the same file"),
            end.to_string(),
        ]
        .join("\n");
        let failed = failed_items(&text).unwrap();
        assert_eq!(failed.len(), 1, "{failed:?}");
        assert!(failed["/timestamp.txt"].contains("too long"));
        // Without the last line, nobody knows what else is missing.
        assert!(failed_items(&error("/a", "connection lost")).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn files_from_windows_are_not_writable_by_everyone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sub/a.txt");
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(&file, "x").unwrap();
        set_mode(&file, 0o666).unwrap();
        normal_permissions(dir.path()).unwrap();
        let mode = |p: &Path| p.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&file), 0o644);
        assert_eq!(mode(&dir.path().join("sub")), 0o755);
    }

    #[test]
    fn parses_versions() {
        assert_eq!(
            parse_version("restic 0.19.1 compiled with go1.26"),
            Some((0, 19))
        );
        assert_eq!(parse_version("restic 0.20.0-dev (abc)"), Some((0, 20)));
        assert_eq!(parse_version("something else"), None);
    }

    #[test]
    fn explains_json_errors() {
        let text = "{\"message_type\":\"error\",\"error\":{\"message\":\"access denied\"},\"during\":\"archival\",\"item\":\"C:\\\\a\"}\nplain\n";
        assert_eq!(error_messages(text), ["C:\\a: access denied", "plain"]);
    }
}
