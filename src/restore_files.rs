//! Puts restored files in place without ever losing what is already there.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use walkdir::WalkDir;

use crate::config::ConflictMode;
use crate::{proc, util};

/// A person's answer when a restored file differs from the existing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Restore this file and keep the existing one as `.bak`.
    Replace,
    /// Leave the existing file alone.
    Skip,
    /// The same as `Replace`, and stop asking.
    ReplaceAll,
    /// The same as `Skip`, and stop asking.
    SkipAll,
}

/// Decides what happens to existing files, remembering "for all" answers.
pub struct Policy<'a> {
    /// The current rule. An answer "for all" changes it.
    pub mode: ConflictMode,
    /// Asks the user. `None` when nobody is there.
    pub ask: Option<&'a dyn Fn(&Path) -> Choice>,
}

impl Policy<'_> {
    /// Whether to replace the existing file at `path`.
    fn replace(&mut self, path: &Path) -> bool {
        match self.mode {
            ConflictMode::OverwriteKeepBak => true,
            ConflictMode::Skip => false,
            ConflictMode::AskPerItem => match self.ask.map(|ask| ask(path)) {
                Some(Choice::Replace) => true,
                Some(Choice::ReplaceAll) => {
                    self.mode = ConflictMode::OverwriteKeepBak;
                    true
                }
                Some(Choice::SkipAll) => {
                    self.mode = ConflictMode::Skip;
                    false
                }
                // Nobody to ask: the existing file wins.
                Some(Choice::Skip) | None => false,
            },
        }
    }
}

/// Counts what happened, for the summary at the end.
#[derive(Debug, Default, PartialEq)]
pub struct Stats {
    /// Files put in place.
    pub restored: usize,
    /// Files that were already there with the same contents.
    pub unchanged: usize,
    /// Existing files that were left as they are.
    pub skipped: usize,
    /// Existing files that were renamed first.
    pub kept_as_bak: usize,
    /// Links missing from the destination. They are not recreated.
    pub links: usize,
    /// One line for each file that could not be restored.
    pub failed: Vec<String>,
}

impl Stats {
    /// Adds the counts from another folder.
    pub fn add(&mut self, other: Stats) {
        self.restored += other.restored;
        self.unchanged += other.unchanged;
        self.skipped += other.skipped;
        self.kept_as_bak += other.kept_as_bak;
        self.links += other.links;
        self.failed.extend(other.failed);
    }
}

/// Moves everything under `src` into `dst`. One unwritable file does not stop
/// the others; it is listed in `Stats::failed`.
pub fn merge_tree(src: &Path, dst: &Path, policy: &mut Policy) -> Result<Stats> {
    let mut stats = Stats::default();
    for entry in WalkDir::new(src).min_depth(1) {
        proc::check_cancelled()?;
        let entry = entry?;
        let target = dst.join(entry.path().strip_prefix(src)?);
        let kind = entry.file_type();
        if kind.is_symlink() {
            // Windows makes its own, such as "My Music" inside every Documents.
            let present = target.is_symlink();
            stats.links += usize::from(!present);
        } else if kind.is_dir() {
            // An empty folder is worth restoring; a clash is reported per file.
            if !target.exists() {
                let _ = fs::create_dir_all(&target);
            }
        } else if let Err(e) = place(entry.path(), &target, policy, &mut stats) {
            stats.failed.push(format!("{}: {e:#}", target.display()));
        }
    }
    Ok(stats)
}

/// Places one file, honouring the policy when a different file exists.
pub fn place(src: &Path, dst: &Path, policy: &mut Policy, stats: &mut Stats) -> Result<()> {
    let existing = match fs::symlink_metadata(dst) {
        Ok(meta) => Some(meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).context("inspect existing file"),
    };
    // Something is already there. Compare first, then ask the policy.
    let mut bak = None;
    if let Some(meta) = existing {
        if meta.is_dir() {
            bail!("a folder with this name already exists");
        }
        if same_contents(src, dst).unwrap_or(false) {
            stats.unchanged += 1;
            return Ok(());
        }
        if !policy.replace(dst) {
            stats.skipped += 1;
            return Ok(());
        }
        bak = Some(set_aside(dst)?);
    }
    if let Err(e) = move_file(src, dst) {
        // Never leave the person without the file they had.
        if let Some(bak) = &bak {
            fs::rename(bak, dst)
                .with_context(|| format!("{e:#}; your file is safe at {}", bak.display()))?;
        }
        return Err(e);
    }
    stats.restored += 1;
    stats.kept_as_bak += usize::from(bak.is_some());
    Ok(())
}

/// Renames `path` to the first free `.bak` name.
fn set_aside(path: &Path) -> Result<PathBuf> {
    let name = path.file_name().context("no file name")?;
    for i in 0..10_000 {
        let mut bak = name.to_os_string();
        bak.push(".bak");
        if i > 0 {
            bak.push(format!(".{i}"));
        }
        let candidate = path.with_file_name(bak);
        if fs::symlink_metadata(&candidate).is_err() {
            fs::rename(path, &candidate).context("keep the existing file as .bak")?;
            return Ok(candidate);
        }
    }
    bail!("too many .bak copies already exist")
}

/// Moves by renaming, or by copying when the target is on another drive.
fn move_file(src: &Path, dst: &Path) -> Result<()> {
    let parent = dst.parent().context("no parent folder")?;
    fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    copy_file(src, dst)
}

/// Writes a checklist. An existing one that differs is kept as `.bak`, because
/// the person may have ticked things off.
pub fn write_checklist(path: &Path, text: &[u8]) -> Result<()> {
    if fs::read(path).is_ok_and(|old| old != text) {
        set_aside(path)?;
    }
    util::write_atomic(path, text)
}

/// Copies through a temporary file, keeping the modification time.
pub fn copy_file(src: &Path, dst: &Path) -> Result<()> {
    let parent = dst.parent().context("no parent folder")?;
    fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    let mut input = File::open(src).with_context(|| format!("open {}", src.display()))?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).context("create file")?;
    io::copy(&mut input, tmp.as_file_mut()).context("copy")?;
    if let Ok(modified) = input.metadata().and_then(|m| m.modified()) {
        let _ = tmp.as_file().set_modified(modified);
    }
    // Temporary files are private. Moving would have kept the permissions, so
    // copying has to as well.
    #[cfg(unix)]
    tmp.as_file()
        .set_permissions(input.metadata()?.permissions())?;
    tmp.as_file().sync_all()?;
    tmp.persist(dst)
        .with_context(|| format!("write {}", dst.display()))?;
    Ok(())
}

/// Compares two files, by size first and then byte by byte.
fn same_contents(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let len = a.metadata()?.len();
    if len != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    let mut left = len;
    while left > 0 {
        let n = left.min(x.len() as u64) as usize;
        a.read_exact(&mut x[..n])?;
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
        left -= n as u64;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
        for (root, name, text) in [
            (&src, "same.txt", "same"),
            (&dst, "same.txt", "same"),
            (&src, "sub/diff.txt", "from backup"),
            (&dst, "sub/diff.txt", "edited"),
            (&src, "new.txt", "new"),
        ] {
            let p = root.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        (dir, src, dst)
    }

    fn policy(mode: ConflictMode) -> Policy<'static> {
        Policy { mode, ask: None }
    }

    #[test]
    fn keeps_existing_as_bak_and_leaves_identical_alone() {
        let (_d, src, dst) = setup();
        fs::write(dst.join("sub/diff.txt.bak"), "older").unwrap();
        let stats = merge_tree(&src, &dst, &mut policy(ConflictMode::OverwriteKeepBak)).unwrap();
        assert_eq!(
            (stats.restored, stats.unchanged, stats.kept_as_bak),
            (2, 1, 1)
        );
        let read = |p: &str| fs::read_to_string(dst.join(p)).unwrap();
        assert_eq!(read("sub/diff.txt"), "from backup");
        assert_eq!(read("sub/diff.txt.bak"), "older");
        assert_eq!(read("sub/diff.txt.bak.1"), "edited");
        assert!(!dst.join("same.txt.bak").exists());
    }

    #[test]
    fn skip_and_unanswered_questions_change_nothing() {
        for mode in [ConflictMode::Skip, ConflictMode::AskPerItem] {
            let (_d, src, dst) = setup();
            let stats = merge_tree(&src, &dst, &mut policy(mode)).unwrap();
            assert_eq!((stats.restored, stats.skipped), (1, 1));
            assert_eq!(
                fs::read_to_string(dst.join("sub/diff.txt")).unwrap(),
                "edited"
            );
        }
    }

    #[test]
    fn answers_for_all_are_remembered() {
        let (_d, src, dst) = setup();
        fs::write(src.join("b.txt"), "1").unwrap();
        fs::write(dst.join("b.txt"), "2").unwrap();
        let asked = std::cell::Cell::new(0);
        let ask = |_: &Path| {
            asked.set(asked.get() + 1);
            Choice::ReplaceAll
        };
        let mut p = Policy {
            mode: ConflictMode::AskPerItem,
            ask: Some(&ask),
        };
        let stats = merge_tree(&src, &dst, &mut p).unwrap();
        assert_eq!((asked.get(), stats.kept_as_bak), (1, 2));
    }

    #[test]
    fn a_checklist_with_ticks_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("restored/apps.md");
        write_checklist(&list, b"- [ ] VLC").unwrap();
        write_checklist(&list, b"- [ ] VLC").unwrap();
        assert!(!dir.path().join("restored/apps.md.bak").exists());
        fs::write(&list, "- [x] VLC").unwrap();
        write_checklist(&list, b"- [ ] VLC").unwrap();
        let read = |name: &str| fs::read_to_string(dir.path().join("restored").join(name));
        assert_eq!(read("apps.md").unwrap(), "- [ ] VLC");
        assert_eq!(read("apps.md.bak").unwrap(), "- [x] VLC");
    }

    /// Copying happens when the target is on another drive.
    #[cfg(unix)]
    #[test]
    fn copies_keep_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (src, dst) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&src, "x").unwrap();
        fs::set_permissions(&src, fs::Permissions::from_mode(0o644)).unwrap();
        copy_file(&src, &dst).unwrap();
        assert_eq!(dst.metadata().unwrap().permissions().mode() & 0o777, 0o644);
    }

    #[cfg(unix)]
    #[test]
    fn only_missing_links_are_reported() {
        use std::os::unix::fs::symlink;
        let (_d, src, dst) = setup();
        for link in [src.join("here"), dst.join("here"), src.join("missing")] {
            symlink("sub", link).unwrap();
        }
        let stats = merge_tree(&src, &dst, &mut policy(ConflictMode::OverwriteKeepBak)).unwrap();
        assert_eq!(stats.links, 1);
        assert!(!dst.join("missing").is_symlink());
    }

    #[test]
    fn one_blocked_file_does_not_stop_the_rest() {
        let (_d, src, dst) = setup();
        fs::create_dir_all(dst.join("new.txt")).unwrap();
        let stats = merge_tree(&src, &dst, &mut policy(ConflictMode::OverwriteKeepBak)).unwrap();
        assert_eq!(stats.failed.len(), 1);
        assert_eq!(stats.restored, 1);
    }
}
