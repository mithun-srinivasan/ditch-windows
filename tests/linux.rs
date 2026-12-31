//! Moving from Windows to Linux: restores a Windows-style backup with the real
//! program. The desktop's tools are replaced by scripts that note their use.
#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use anyhow::Result;
use ditch_windows::engine::{Engine, ModulePreview, SecretDir, State};
use ditch_windows::manifest::ModuleStatus;
use ditch_windows::modules::{Captured, Module, Restored, wifi};
use ditch_windows::{demo, restic};

/// Saves fixed files, as a module would have written them on Windows.
struct FromWindows(&'static str, Vec<(&'static str, Vec<u8>)>);

impl Module for FromWindows {
    fn name(&self) -> &'static str {
        self.0
    }
    fn backup(&self, e: &Engine, id: &str, dir: &Path) -> Result<Captured> {
        if self.0 == "wifi" {
            let secret = SecretDir::new(e)?;
            for (name, text) in &self.1 {
                fs::write(secret.path().join(name), text)?;
            }
            return wifi::store(e, id, dir, &secret);
        }
        for (name, text) in &self.1 {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, text)?;
        }
        Ok(Captured::default())
    }
    fn preview(&self, _: &Engine, _: &Path, _: &ModuleStatus) -> Result<ModulePreview> {
        Ok(ModulePreview::default())
    }
    fn restore(&self, _: &Engine, _: &Path, _: &ModuleStatus) -> Result<Restored> {
        Ok(Restored::default())
    }
}

/// What Windows exports for a network with a password.
const NETWORK: &str = r#"<?xml version="1.0"?><WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>Home</name><SSIDConfig><SSID><name>Home</name></SSID></SSIDConfig><MSM><security><authEncryption><authentication>WPA2PSK</authentication></authEncryption><sharedKey><protected>false</protected><keyMaterial>secret pass</keyMaterial></sharedKey></security></MSM></WLANProfile>"#;

/// Makes a backup below `base` that looks as if it came from Windows. `app` is
/// a winget id, and `font` the contents of a font.
fn windows_backup(base: &Path, binary: PathBuf, app: &str, font: Vec<u8>) -> Engine {
    let apps = format!(
        r#"{{"Sources":[{{"Packages":[{{"PackageIdentifier":"{app}","Version":"3"}},{{"PackageIdentifier":"Microsoft.Office"}}],"SourceDetails":{{"Name":"winget"}}}}]}}"#
    );
    let mut e = demo::engine(base, binary, Box::new(|_| {})).unwrap();
    e.modules = vec![
        Box::new(FromWindows(
            "winget",
            vec![
                (
                    "apps.json",
                    apps.into_bytes(),
                ),
                (
                    "inventory.json",
                    r#"{"captured_at":"2026-01-02T03:04:05Z","manual":[{"name":"Old Game","install_source":"manual"}],"scoop":[{"name":"ripgrep","install_source":"scoop"}]}"#.into(),
                ),
            ],
        )),
        Box::new(FromWindows("wifi", vec![("Home.xml", NETWORK.into())])),
        Box::new(FromWindows(
            "fonts",
            vec![
                (
                    "fonts.json",
                    r#"{"captured_at":"2026-01-02T03:04:05Z","fonts":[{"display_name":"Demo (TrueType)","file_name":"Demo.ttf","backup_file":"files/0000-Demo.ttf","scope":"system"}]}"#.into(),
                ),
                ("files/0000-Demo.ttf", font),
            ],
        )),
        Box::new(FromWindows(
            "theme",
            vec![
                (
                    "theme.json",
                    r#"{"captured_at":"2026-01-02T03:04:05Z","theme":{"wallpaper":"C:\\w.jpg","apps_use_light_theme":0,"accent_color":4292114432},"wallpaper_file":"assets/wallpaper.jpg"}"#.into(),
                ),
                ("assets/wallpaper.jpg", "picture".into()),
            ],
        )),
    ];
    let names = ["winget", "wifi", "fonts", "theme"].map(String::from);
    let manifest = e.backup(&names).unwrap();
    assert!(!manifest.partial, "{manifest:?}");
    e
}

#[test]
fn a_windows_backup_is_restored_on_linux() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    let binary = restic::find("").expect("restic is needed for these tests");
    let e = windows_backup(base, binary.clone(), "VideoLAN.VLC", b"font".into());

    // Stand-ins that write down how they were called.
    let bin = base.join("bin");
    fs::create_dir(&bin).unwrap();
    let log = base.join("calls.log");
    for tool in ["nmcli", "flatpak", "gsettings", "fc-cache"] {
        let path = bin.join(tool);
        // `nmcli connection show` fails while the network is unknown.
        let text = format!(
            "#!/bin/sh\necho \"{tool} $*\" >> '{}'\n[ \"$2\" != show ]\n",
            log.display()
        );
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let home = base.join("new home");
    fs::create_dir(&home).unwrap();
    let run = |desktop: &str, args: &[&str]| {
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let out = Command::new(env!("CARGO_BIN_EXE_ditch-windows"))
            .args(args)
            .args(["--repo", &e.restic.repo])
            .env("PATH", path)
            .env("HOME", &home)
            .env("RESTIC_PASSWORD", demo::PASSPHRASE)
            .env("DITCH_RESTIC_BINARY", &binary)
            .env("DITCH_WINDOWS_HOME", home.join("state"))
            .env("XDG_CURRENT_DESKTOP", desktop)
            .env_remove("XDG_DATA_HOME")
            .env_remove("USERPROFILE")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let errors = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(0), "{text}\n{errors}");
        text
    };

    let gnome = "ubuntu:GNOME";
    let preview = run(gnome, &["restore"]);
    assert!(
        preview.contains("1 app to install from Flathub"),
        "{preview}"
    );
    assert!(preview.contains("3 apps without a match"), "{preview}");
    assert!(!log.exists(), "the preview changed something");

    run(gnome, &["restore", "--apply", "--yes"]);
    let calls = fs::read_to_string(&log).unwrap();
    for want in [
        "flatpak install --user --noninteractive --or-update flathub org.videolan.VLC",
        "nmcli connection add type wifi con-name Home ssid Home wifi-sec.key-mgmt wpa-psk wifi-sec.psk secret pass",
        "gsettings set org.gnome.desktop.interface color-scheme prefer-dark",
        "gsettings set org.gnome.desktop.interface accent-color blue",
        "new%20home/state/restored/wallpaper.jpg",
        "fc-cache -f",
    ] {
        assert!(calls.contains(want), "missing: {want}\n{calls}");
    }
    assert!(
        !calls.contains("libreoffice"),
        "a replacement was installed"
    );
    assert!(home.join(".local/share/fonts/Demo.ttf").is_file());
    let path = home.join("state/restored/apps-on-linux.md");
    let list = fs::read_to_string(&path).unwrap();
    assert!(list.contains("try LibreOffice"), "{list}");
    assert!(list.contains("Old Game"), "{list}");
    assert!(list.contains("ripgrep"), "{list}");

    // Restoring again keeps a list that was worked on, and on Cinnamon does not
    // claim more than the wallpaper.
    fs::write(&path, list.replace("[ ] Old Game", "[x] Old Game")).unwrap();
    let text = run("X-Cinnamon", &["restore", "--apply", "--yes"]);
    let kept = fs::read_to_string(home.join("state/restored/apps-on-linux.md.bak")).unwrap();
    assert!(kept.contains("[x] Old Game"), "{kept}");
    assert!(
        text.contains("could not take over the dark or light mode and the accent color"),
        "{text}"
    );
    let calls = fs::read_to_string(&log).unwrap();
    assert!(calls.contains("org.cinnamon.desktop.background picture-uri"));
}

/// restic reports a file it cannot write and goes on. So should the restore.
#[test]
fn one_failing_file_does_not_cost_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let real = restic::find("").expect("restic is needed for these tests");
    let mut e = demo::engine(dir.path(), real.clone(), Box::new(|_| {})).unwrap();
    let documents = e.home.join("Documents");
    fs::write(documents.join("big.bin"), vec![7; 4 << 20]).unwrap();
    e.backup(&["files".into()]).unwrap();
    fs::remove_dir_all(&documents).unwrap();

    // From here on, restic may not write files larger than 1 MiB.
    let limited = dir.path().join("restic-limited");
    let text = format!(
        "#!/bin/sh\ntrap '' XFSZ\nulimit -f 2048\nexec '{}' \"$@\"\n",
        real.display()
    );
    fs::write(&limited, text).unwrap();
    fs::set_permissions(&limited, fs::Permissions::from_mode(0o755)).unwrap();
    e.restic.binary = limited;

    let backup = e.open(None).unwrap();
    let outcomes = e.restore(&backup, &["files".into()]).unwrap();
    assert_eq!(outcomes[0].state, State::Warning, "{outcomes:?}");
    let notes = outcomes[0].notes.join("\n");
    assert!(notes.contains("Documents/big.bin"), "{notes}");
    assert!(documents.join("welcome.txt").is_file(), "{notes}");
    assert!(!documents.join("big.bin").exists(), "half a file is worse");
}

#[test]
fn leaving_something_out_is_not_a_success() {
    let dir = tempfile::tempdir().unwrap();
    let binary = restic::find("").expect("restic is needed for these tests");
    let mut e = demo::engine(dir.path(), binary.clone(), Box::new(|_| {})).unwrap();
    // The real module finds nothing to read here.
    e.modules = vec![Box::new(FromWindows("fonts", Vec::new()))];
    e.backup(&["fonts".into()]).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ditch-windows"))
        .args(["restore", "--apply", "--yes", "--repo", &e.restic.repo])
        .env("RESTIC_PASSWORD", demo::PASSPHRASE)
        .env("DITCH_RESTIC_BINARY", &binary)
        .env("DITCH_WINDOWS_HOME", dir.path().join("state"))
        .env("HOME", dir.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3), "{out:?}");
}

/// Leftovers of a crash must not keep passwords around, and nobody else may
/// look into a folder in use.
#[test]
fn temporary_folders_are_private_and_do_not_pile_up() {
    let dir = tempfile::tempdir().unwrap();
    let binary = restic::find("").expect("restic is needed for these tests");
    let e = demo::engine(dir.path(), binary, Box::new(|_| {})).unwrap();
    e.backup(&["fonts".into()]).unwrap();
    let secret = SecretDir::new(&e).unwrap();
    let mode = secret.path().metadata().unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);

    let days_ago = |days: u64| SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60);
    let leftover = |name: &str, days: u64| {
        let path = e.data_dir.join("tmp").join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("a"), "x").unwrap();
        let folder = fs::File::open(&path).unwrap();
        folder.set_modified(days_ago(days)).unwrap();
        path
    };
    let password = leftover("secret-old", 2);
    let running = leftover("backup-slow", 2);
    let files = leftover("files-old", 8);
    e.open(None).unwrap();
    assert!(!password.exists() && !files.exists());
    assert!(running.exists(), "a first backup can take days");
}

/// Many distributions package a restic that is too old, so the program brings
/// its own. This needs the internet, so it only runs on CI.
#[test]
fn restic_is_downloaded_when_it_is_missing() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ditch-windows"))
        .args(["setup", "--repo", "/backups"])
        .env("HOME", dir.path())
        .env("DITCH_WINDOWS_HOME", dir.path())
        .env("PATH", "/usr/bin:/bin")
        .env_remove("DITCH_RESTIC_BINARY")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{errors}");
    assert!(dir.path().join("bin/restic").is_file());
}

/// The same restore with the real NetworkManager, Flatpak and GNOME settings.
/// The script installs them, so it only runs on CI.
#[test]
fn a_real_desktop_accepts_the_restore() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let binary = restic::find("").expect("restic is needed for these tests");
    let fonts = Command::new("find")
        .args(["/usr/share/fonts", "-name", "*.ttf"])
        .output()
        .unwrap();
    let fonts = String::from_utf8(fonts.stdout).unwrap();
    let font = fs::read(fonts.lines().next().expect("a font to copy")).unwrap();
    let e = windows_backup(dir.path(), binary.clone(), "Telegram.TelegramDesktop", font);
    let home = dir.path().join("new-home");
    fs::create_dir(&home).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/linux-e2e.sh");
    let status = Command::new("bash")
        .arg(script)
        .arg(env!("CARGO_BIN_EXE_ditch-windows"))
        .arg(&e.restic.repo)
        .arg(&home)
        .env("RESTIC_PASSWORD", demo::PASSPHRASE)
        .env("DITCH_RESTIC_BINARY", &binary)
        .status()
        .unwrap();
    assert!(status.success(), "see the output of the script above");
}

/// The demo that people start from the website.
#[test]
fn the_demo_command_works_and_cleans_up() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new("sh")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/site/demo.sh"))
        .env("TMPDIR", dir.path())
        .env_remove("DITCH_RESTIC_BINARY")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}\n{errors}");
    assert!(text.contains("Restore finished"), "{text}\n{errors}");
    let left: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
    assert!(left.is_empty(), "left behind: {left:?}");
}

/// Builds the packages for Debian and Arch and installs them on clean systems.
#[test]
fn packages_can_be_installed() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = env!("CARGO_MANIFEST_DIR");
    let status = Command::new("python3")
        .arg(format!("{root}/packaging/deb.py"))
        .arg(env!("CARGO_BIN_EXE_ditch-windows"))
        .args([env!("CARGO_PKG_VERSION"), "amd64"])
        .arg(dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    let in_container = |image: &str, folder: &str, script: &str| {
        let out = Command::new("docker")
            .args(["run", "--rm", "-v", &format!("{folder}:/pkg:ro"), image])
            .args(["bash", "-ec", script])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let errors = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{image}: {text}\n{errors}");
        assert!(text.contains("ditch-windows "), "{image}: {text}");
    };
    // The test build is linked to the C library of the machine that made it,
    // so it only starts on the same Ubuntu. Releases are linked statically.
    let release = fs::read_to_string("/etc/os-release").unwrap();
    let version = release
        .lines()
        .find_map(|l| l.strip_prefix("VERSION_ID="))
        .unwrap()
        .trim_matches('"');
    in_container(
        &format!("ubuntu:{version}"),
        &dir.path().to_string_lossy(),
        "apt-get update -qq; apt-get install -y -qq --no-install-recommends /pkg/*.deb >/dev/null; ditch-windows --version; test -f /usr/share/applications/ditch-windows.desktop",
    );
    in_container(
        "archlinux:base-devel",
        &format!("{root}/packaging/arch"),
        "useradd -m u; cp /pkg/PKGBUILD /home/u; chown -R u /home/u; pacman -Sy --noconfirm --needed curl bzip2 >/dev/null; cd /home/u; su u -c 'makepkg --noconfirm' >/dev/null; pacman -U --noconfirm ./*.pkg.tar.* >/dev/null; ditch-windows --version",
    );
}
