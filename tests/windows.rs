//! The demo that people start from the website. It downloads the latest
//! release, so it only runs on CI.
#![cfg(windows)]

use std::process::Command;

#[test]
fn the_demo_command_works_and_cleans_up() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let script = concat!(env!("CARGO_MANIFEST_DIR"), r"\site\demo.ps1");
    let out = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script])
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        // PowerShell 7 starts the tests on CI, and its modules confuse this one.
        .env_remove("PSModulePath")
        .env_remove("DITCH_RESTIC_BINARY")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}\n{errors}");
    assert!(text.contains("Restore finished"), "{text}\n{errors}");
    let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert!(left.is_empty(), "left behind: {left:?}");
}
