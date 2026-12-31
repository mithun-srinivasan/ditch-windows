# Roadmap and project ideas

Where ditch-windows could go next. These are ideas, not promises. If one interests you, open an issue and say how you would approach it.

Each idea lists what it needs, where to start in the code, and how we would know that it is done.

## Known gaps

What the project does not do well yet:

- There is no ready-made download for Linux.
- On Linux, the tests check which commands are run, not what a real desktop does with them.
- The list of matching apps is short.
- On Windows, reinstalling apps, adding Wi-Fi networks and running on ARM64 are not tested automatically.
- Settings inside apps are not saved.
- Old backups can only be removed with restic.
- The program is not code-signed, so SmartScreen warns about it.

## Larger projects

### Save the settings of apps

The most useful thing that is missing. A restored editor or terminal should feel like yours again, also when Linux keeps its settings somewhere else.

- **Idea:** a small, reviewed catalog that says where each app keeps its settings and what must be left out, such as caches and access tokens. A new module saves and restores them.
- **Skills:** Rust, some knowledge of Windows, care with other people's secrets
- **Start at:** `src/modules/files.rs`, `src/modules/mod.rs`
- **Done when:** ten popular apps come back in a CI test, and adding an app needs no Rust
- **Size:** large

### Scheduled backups

A backup is only useful if it is recent.

- **Idea:** set up a task in the Windows Task Scheduler from the interface, keep the passphrase in the Windows Credential Manager, and show when the last run failed.
- **Skills:** Rust, Windows API
- **Start at:** `src/platform.rs`, `src/tui/mod.rs`
- **Done when:** a scheduled run is proven on CI, and a failure cannot go unnoticed
- **Size:** medium

### Remove old backups

- **Idea:** rules such as "keep 7 daily and 4 weekly backups", with a preview of what would be deleted. All snapshots of a backup must go together, never only some of them.
- **Skills:** Rust, restic
- **Start at:** `src/restic.rs`, `Engine::list`
- **Done when:** tests show that no remaining backup can lose a snapshot, not even if the program is stopped halfway
- **Size:** medium

### Test on real machines

- **Idea:** cover what is missing above: GNOME and Plasma in a virtual machine, a real NetworkManager, winget with a few small apps, and ARM64 runners.
- **Skills:** PowerShell, GitHub Actions, Windows
- **Start at:** `scripts/windows-e2e.ps1`, `.github/workflows/ci.yml`
- **Done when:** every module is restored on CI, on both processor types
- **Size:** medium

### Bring over browser profiles

- **Idea:** bookmarks, extensions and settings of Firefox and Chrome-like browsers, moved to where the Linux version looks for them. Saved passwords stay out: they are tied to Windows, and browsers sync them.
- **Skills:** Rust, file formats of browsers
- **Start at:** `src/modules/`, `src/modules/linux_apps.tsv`
- **Done when:** a Firefox profile from Windows opens in the Flatpak version, with tests
- **Size:** medium

## Good first contributions

- Add apps you know to the list for Linux (`src/modules/linux_apps.tsv`)
- Add a language (`src/lang/`)
- Support another desktop, such as Xfce (`src/platform_linux.rs`)
- Reinstall Scoop and Chocolatey apps, which are only listed today (`src/modules/apps.rs`)
- Save the mouse pointer scheme and the lock screen picture (`src/modules/theme.rs`)
- Add `--json` to `ditch-windows list` for scripts (`src/main.rs`)
- Show the size of each folder while choosing what to save (`src/tui/view.rs`)

## Not planned

- **Saving browser passwords.** Browsers sync them, and a tool that extracts them looks like malware.
- **A copy of the whole disk.** Good tools exist, and it would bring back the mess you wanted to leave.
- **Working around protections in Windows**, such as the one on default apps.
- **Telemetry.**
