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
