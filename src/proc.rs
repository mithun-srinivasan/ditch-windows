//! Runs other programs: streamed output, no console windows, cancellable.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};

/// Set when the user asks to stop. One flag for the whole program is enough,
/// because only one job runs at a time.
static CANCELLED: AtomicBool = AtomicBool::new(false);

/// The error for work the user stopped. Callers look for this type so that
/// stopping is not reported as a failure.
#[derive(Debug, thiserror::Error)]
#[error("stopped before it finished")]
pub struct Cancelled;

/// Asks the running job to stop. Safe to call from a Ctrl+C handler.
pub fn cancel() {
    CANCELLED.store(true, Ordering::SeqCst);
}

/// Clears an earlier request before new work begins.
pub fn reset_cancel() {
    CANCELLED.store(false, Ordering::SeqCst);
}

/// Returns an error once the user has asked to stop.
pub fn check_cancelled() -> Result<()> {
    if CANCELLED.load(Ordering::SeqCst) {
        return Err(Cancelled.into());
    }
    Ok(())
}

/// What a finished program left behind.
#[derive(Debug)]
pub struct Output {
    /// Exit code, or -1 when the system reports none.
    pub code: i32,
    /// The stdout lines that the caller chose to keep.
    pub stdout: String,
    /// Everything written to stderr.
    pub stderr: String,
}

impl Output {
    /// True when the program reported success.
    pub fn ok(&self) -> bool {
        self.code == 0
    }

    /// The most useful line to show a person when the program failed.
    pub fn message(&self) -> String {
        // Progress bars rewrite one line with `\r`, so split on that too and
        // take the last line that says something.
        let pick = |s: &str| {
            s.split(['\n', '\r'])
                .map(str::trim)
                .rfind(|l| l.chars().any(char::is_alphanumeric))
                .map(|l| crate::util::truncate(l, 400))
        };
        pick(&self.stderr)
            .or_else(|| pick(&self.stdout))
            .unwrap_or_else(|| format!("exit code {}", self.code))
    }
}

/// Runs `cmd`, passing each stdout line to `on_line`. Lines are collected into
/// the result only when `on_line` returns true.
pub fn run(cmd: &mut Command, mut on_line: impl FnMut(&str) -> bool) -> Result<Output> {
    check_cancelled()?;
    let program = cmd.get_program().to_string_lossy().into_owned();
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// Win32 process flag. Without it a console window flashes up when
        /// there is no console to share.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().with_context(|| format!("start {program}"))?;
    let stdout = child.stdout.take().context("no stdout")?;
    let mut stderr = child.stderr.take().context("no stderr")?;

    // Read both pipes on their own threads. A program blocks once a pipe is
    // full, so reading them one after the other could hang. The channel is
    // bounded, so a chatty program cannot fill the memory.
    let (tx, rx) = mpsc::sync_channel::<String>(1024);
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut buf = Vec::new();
        while matches!(reader.read_until(b'\n', &mut buf), Ok(n) if n > 0) {
            if tx.send(String::from_utf8_lossy(&buf).into_owned()).is_err() {
                break;
            }
            buf.clear();
        }
    });
    let errors = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });

    // Wake up at least every 100 ms, even in silence, to notice a request to
    // stop.
    let mut kept = String::new();
    loop {
        if let Err(stop) = check_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(stop);
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                if on_line(line.trim_end_matches(['\r', '\n'])) {
                    kept.push_str(&line);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    // Output has ended, but the program may still be shutting down.
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if let Err(stop) = check_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(stop);
        }
        thread::sleep(Duration::from_millis(20));
    };
    Ok(Output {
        code: status.code().unwrap_or(-1),
        stdout: kept,
        stderr: errors.join().unwrap_or_default(),
    })
}

/// Finds a program on PATH.
pub fn which(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) && Path::new(name).extension().is_none() {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(&file))
        // App execution aliases such as winget.exe fail metadata() but exist.
        .find(|p| p.symlink_metadata().is_ok_and(|m| !m.is_dir()))
}

/// A tool that ships with Windows, addressed by full path so a lookalike in
/// PATH or the current folder is never run.
pub fn system_tool(name: &str) -> Command {
    match std::env::var_os("SystemRoot") {
        Some(root) if cfg!(windows) => Command::new(
            Path::new(&root)
                .join("System32")
                .join(format!("{name}.exe")),
        ),
        _ => Command::new(name),
    }
}
