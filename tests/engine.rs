//! End-to-end tests with the real restic. Set DITCH_RESTIC_BINARY if restic is
//! not on PATH.

use std::fs;
use std::path::Path;

use ditch_windows::config::ConflictMode;
use ditch_windows::engine::{Engine, State};
use ditch_windows::restic::{self, Restic, ResticError};
use ditch_windows::{demo, modules};

/// The demo engine, using the restic installed on this machine.
fn engine(base: &Path) -> Engine {
    let binary = restic::find("").expect("restic is needed for these tests");
    demo::engine(base, binary, Box::new(|_| {})).unwrap()
}

/// Every module of the demo.
fn all() -> Vec<String> {
    demo::MODULES.map(String::from).to_vec()
}

/// Contents of a file in the made-up home folder.
fn read(e: &Engine, rel: &str) -> String {
    fs::read_to_string(e.home.join(rel)).unwrap()
}

#[test]
fn backup_preview_restore_verify() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let original = read(&e, "Documents/welcome.txt");
    let manifest = e.backup(&all()).unwrap();
    assert!(!manifest.partial, "{manifest:?}");
    // node_modules and *.tmp are excluded.
    assert_eq!(manifest.modules["files"].item_count, 5);

    demo::simulate_edit(&e.home).unwrap();
    let edited = read(&e, "Documents/welcome.txt");
    let opened = e.open(None).unwrap();
    let previews = e.preview(&opened);
    let files = previews.iter().find(|p| p.name == "files").unwrap();
    assert_eq!((files.files, files.existing), (5, 4), "{files:?}");
    assert_eq!(read(&e, "Documents/welcome.txt"), edited, "preview wrote");
    assert!(!e.home.join("Desktop/readme.txt").exists());

    let outcomes = e.restore(&opened, &all()).unwrap();
    assert!(
        outcomes.iter().all(|o| o.state == State::Done),
        "{outcomes:?}"
    );
    assert_eq!(read(&e, "Documents/welcome.txt"), original);
    assert_eq!(read(&e, "Documents/welcome.txt.bak"), edited);
    assert!(e.home.join("Desktop/readme.txt").exists());
    assert!(!e.home.join("Documents/notes/todo.md.bak").exists());

    let (id, checks) = e.verify(None, true).unwrap();
    assert_eq!(id, manifest.backup_id);
    assert!(checks.iter().all(|o| o.state == State::Done), "{checks:?}");
    drop(opened);
    let left: Vec<_> = fs::read_dir(e.data_dir.join("tmp")).unwrap().collect();
    assert!(left.is_empty(), "temporary files left: {left:?}");
}

#[test]
fn an_older_backup_can_be_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = engine(dir.path());
    let files = ["files".to_string()];
    let note = e.home.join("Documents/note.txt");
    fs::write(&note, "old").unwrap();
    let old = e.backup(&files).unwrap().backup_id;
    fs::write(&note, "new").unwrap();
    let new = e.backup(&files).unwrap().backup_id;

    let ids: Vec<_> = e.list().unwrap().into_iter().map(|b| b.id).collect();
    assert_eq!(ids, [new.clone(), old.clone()]);
    assert_eq!(e.open(None).unwrap().manifest.backup_id, new);
    assert_eq!(
        e.open(Some(&old[..old.len() - 2]))
            .unwrap()
            .manifest
            .backup_id,
        old
    );
    assert!(e.open(Some("2")).is_err(), "ambiguous prefix");
    assert!(e.open(Some("nope")).is_err());

    e.config.conflict_mode = ConflictMode::Skip;
    let opened = e.open(Some(&old)).unwrap();
    e.restore(&opened, &files).unwrap();
    assert_eq!(fs::read_to_string(&note).unwrap(), "new");
    e.config.conflict_mode = ConflictMode::OverwriteKeepBak;
    e.restore(&opened, &files).unwrap();
    assert_eq!(fs::read_to_string(&note).unwrap(), "old");
}

#[test]
fn repository_problems_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    assert!(!e.restic.exists().unwrap());
    let err = e.list().unwrap_err();
    assert!(
        matches!(err.downcast_ref(), Some(ResticError::NoRepository(_))),
        "{err:#}"
    );
    e.restic.init().unwrap();
    assert!(e.restic.exists().unwrap());
    assert!(
        e.open(None)
            .err()
            .unwrap()
            .to_string()
            .contains("no ditch-windows backups")
    );
    let wrong = Restic::new(
        e.restic.repo.clone(),
        "wrong".into(),
        e.restic.binary.clone(),
    );
    let err = wrong.exists().unwrap_err();
    assert!(
        matches!(err.downcast_ref(), Some(ResticError::WrongPassphrase)),
        "{err:#}"
    );
}

#[test]
fn missing_folders_make_a_backup_partial() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    fs::remove_dir_all(e.home.join("Pictures")).unwrap();
    let m = e.backup(&["files".into()]).unwrap();
    assert!(m.partial);
    assert!(m.modules["files"].warnings[0].contains("Pictures"));
}

/// The record of a backup can outlive the data that belongs to it.
#[test]
fn verify_notices_that_the_networks_are_gone() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let manifest = e.backup(&["wifi".into(), "fonts".into()]).unwrap();
    let out = std::process::Command::new(&e.restic.binary)
        .args(["forget", &manifest.modules["wifi"].snapshots[0]])
        .env("RESTIC_REPOSITORY", &e.restic.repo)
        .env("RESTIC_PASSWORD", demo::PASSPHRASE)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let (_, checks) = e.verify(None, false).unwrap();
    let state = |name: &str| checks.iter().find(|o| o.module == name).unwrap().state;
    assert_eq!(state("wifi"), State::Failed, "{checks:?}");
    assert_eq!(state("fonts"), State::Done, "{checks:?}");
}

/// The backup folder may be inside a saved folder, and its name may contain
/// characters that mean something in a pattern.
#[test]
fn the_repository_is_not_saved_into_itself() {
    let dir = tempfile::tempdir().unwrap();
    let mut e = engine(dir.path());
    let repo = e.home.join("Documents/Backups [old]");
    e.restic = Restic::new(
        repo.to_string_lossy().into_owned(),
        demo::PASSPHRASE.into(),
        e.restic.binary.clone(),
    );
    let manifest = e.backup(&["files".into()]).unwrap();
    assert_eq!(manifest.modules["files"].item_count, 5, "{manifest:?}");
}

/// Windows can keep Documents on a server, as `\\server\share\Documents`.
#[cfg(windows)]
#[test]
fn folders_on_a_server_can_be_restored() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let local = dir.path().canonicalize().unwrap();
    let local = local.to_string_lossy().replace(r"\\?\", "");
    // Every Windows shares its drives with administrators under this name.
    let shared = format!(r"\\localhost\{}$\{}\shared", &local[..1], &local[3..]);
    let shared = std::path::PathBuf::from(shared);
    if let Err(e) = fs::create_dir(&shared) {
        // Only administrators may use it, which CI is.
        assert!(std::env::var_os("CI").is_none(), "{e}");
        return;
    }
    fs::write(shared.join("a.txt"), "x").unwrap();
    e.restic.init().unwrap();
    let options = restic::BackupOptions {
        tags: Vec::new(),
        excludes: &[],
        vss: false,
    };
    let saved = e
        .restic
        .backup(std::slice::from_ref(&shared), &options, &|_| {})
        .unwrap();
    let source = shared.to_string_lossy();
    let prefix = restic::snapshot_path(&source);
    let mut listed = Vec::new();
    e.restic
        .list_files(&saved.snapshot, |path, _| listed.push(path.to_string()))
        .unwrap();
    assert_eq!(listed, [format!("{prefix}/a.txt")]);
    let target = dir.path().join("out");
    let failed = e
        .restic
        .restore(&saved.snapshot, &source, &target, &|_| {})
        .unwrap();
    assert!(failed.is_empty(), "{failed:?}");
    assert!(target.join("a.txt").is_file());
}

#[test]
fn every_module_has_a_description() {
    for m in modules::all() {
        assert_ne!(modules::describe(m.name()).0, "Unknown");
    }
}

/// Files must not come back with the old PC's permissions, because the old
/// account does not exist on a fresh Windows.
#[cfg(windows)]
#[test]
fn restored_files_do_not_keep_old_permissions() {
    let acl = |path: &Path, args: &[&str]| {
        let out = std::process::Command::new("icacls")
            .arg(path)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let note = e.home.join("Desktop/readme.txt");
    // An extra permission plays the part of the old PC's account.
    acl(&note, &["/grant", "*S-1-5-32-546:R"]);
    assert!(acl(&note, &[]).contains("Guests"));
    e.backup(&["files".into()]).unwrap();
    fs::remove_file(&note).unwrap();
    e.restore(&e.open(None).unwrap(), &["files".into()])
        .unwrap();
    assert!(!acl(&note, &[]).contains("Guests"));
}
