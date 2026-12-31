<img src="site/logo-tile.svg" width="240" alt="A stick figure wearing a crown throws a window into a trash bin">

# ditch-windows

**Pack up Windows. Put it back.**

Reinstalling Windows takes twenty minutes. Getting *your* PC back takes a weekend. ditch-windows saves your apps, Wi-Fi networks, fonts, theme and files into one encrypted backup, and puts them back on a fresh Windows.

It is a free, open-source terminal tool: one small `.exe`, nothing else to install.

[Website](https://mithun-srinivasan.github.io/ditch-windows) | [Download](https://github.com/mithun-srinivasan/ditch-windows/releases/latest) | [![CI](https://github.com/mithun-srinivasan/ditch-windows/actions/workflows/ci.yml/badge.svg)](https://github.com/mithun-srinivasan/ditch-windows/actions/workflows/ci.yml)

## Install

In PowerShell:

```powershell
irm https://mithun-srinivasan.github.io/ditch-windows/install.ps1 | iex
```

Or download the zip for your PC from [Releases](https://github.com/mithun-srinivasan/ditch-windows/releases/latest) and unpack it anywhere. The program is not code-signed yet, so Windows may show a SmartScreen warning for a file you downloaded in the browser.

To try it without touching anything of yours:

```powershell
ditch-windows demo --interactive
```

## Move to a fresh Windows

1. Run `ditch-windows` and choose a location **on another drive** or in the cloud. A backup on `C:` is erased with everything else.
2. Choose a passphrase and keep it somewhere other than this PC. **If you lose it, nobody can open the backup.**
3. Choose **Back up**, then **Verify**.
4. Reinstall Windows and install ditch-windows again.
5. Choose the same location, then **Restore**. You see a preview first, and nothing changes until you say yes.

## What it saves

| | Saved | How it comes back |
| --- | --- | --- |
| **Apps** | Everything winget can reinstall, plus a list of what it cannot | `winget` installs the latest versions; the rest becomes a checklist |
| **Files** | Documents, Desktop, Pictures, Downloads, or any folders you choose | Put back in place, even if Windows keeps them somewhere new |
| **Wi-Fi** | Networks and passwords | Added back, ready to connect |
| **Fonts** | Fonts that did not come with Windows | Installed and registered |
| **Theme** | Wallpaper, accent color, light or dark mode | Applied |
| **Default apps** | Which app opens what | A checklist, because Windows only lets *you* change these |

It does **not** save browser passwords, licenses, drivers, app settings, or files that exist only in OneDrive.

## How your data is protected

- Backups are encrypted and deduplicated by [restic](https://restic.net). ditch-windows downloads a pinned version and checks its checksum.
- A restore keeps files that differ as `.bak`. Identical files are left alone.
- Wi-Fi passwords exist unencrypted only in a private temporary folder, which is overwritten and deleted right after use.
- Your passphrase is never written to disk.
- There is no telemetry. The program goes online to download restic, to run winget, and to reach your backup location if it is remote.

No backup tool deserves blind trust: keep a second copy of anything you cannot lose.

## How it works

```mermaid
flowchart LR
    pc["Your PC<br>apps, files, Wi-Fi,<br>fonts, theme"] -->|back up| dw[ditch-windows]
    dw -->|encrypted by restic| repo[("USB drive<br>or cloud")]
    repo -->|preview, then restore| dw2[ditch-windows]
    dw2 --> new["Fresh Windows"]
```

One Rust program decides what to save and how to put it back. [restic](https://restic.net) stores and encrypts it, and winget installs your apps. The [architecture guide](docs/ARCHITECTURE.md) explains the rest, with diagrams.

## Commands

Everything in the full-screen interface also works from scripts:

```text
ditch-windows                      Open the full-screen interface
ditch-windows backup               Back up this PC
ditch-windows list                 List backups
ditch-windows restore              Preview a restore
ditch-windows restore --apply      Restore after a preview and a question
ditch-windows verify               Check the newest backup for damage
ditch-windows demo                 Try everything on made-up data
```

The [user guide](docs/USER_GUIDE.md) covers all options, backup locations such as S3 and Google Drive, settings, scripts and troubleshooting.

## Coming from v0.1

Version 0.2 is a rewrite in Rust. It reads v0.1 backups and config files. Please upgrade: v0.1 could open the newest backup when you asked for an older one.

## Documentation

| For users | For contributors |
| --- | --- |
| [User guide](docs/USER_GUIDE.md) | [Architecture](docs/ARCHITECTURE.md) |
| [Where things are stored](docs/STORAGE.md) | [Development guide](docs/DEVELOPMENT.md) |
| [Reporting a security problem](SECURITY.md) | [Design decisions](docs/DESIGN_DECISIONS.md) |
| [Release notes](docs/releases) | [Backup format](docs/BACKUP_FORMAT.md) |

## Contributing

Help is welcome, and most of the code can be built and tested without Windows. Start with [CONTRIBUTING.md](CONTRIBUTING.md), or pick something from the [roadmap](docs/ROADMAP.md).

## License

[MIT](LICENSE). Not affiliated with Microsoft, the Rust Project or the Rust Foundation.
