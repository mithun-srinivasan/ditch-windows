<img src="site/icon.svg" width="240" alt="A stick figure wearing a crown throws a window into a trash bin">

# ditch-windows

**Ditch Windows. Keep your stuff.**

Installing Linux takes twenty minutes. Making it feel like *yours* takes weeks. ditch-windows packs your apps, Wi-Fi networks, fonts, theme and files on Windows into one encrypted backup, and unpacks them on Linux.

It is a free, open-source terminal tool, in English, German, Spanish and French. Changed your mind? The same backup also restores a fresh Windows.

[Website](https://mithun-srinivasan.github.io/ditch-windows) | [Download](https://github.com/mithun-srinivasan/ditch-windows/releases/latest) | [![CI](https://github.com/mithun-srinivasan/ditch-windows/actions/workflows/ci.yml/badge.svg)](https://github.com/mithun-srinivasan/ditch-windows/actions/workflows/ci.yml)

## Install

**On Windows**, in PowerShell:

```powershell
irm https://mithun-srinivasan.github.io/ditch-windows/install.ps1 | iex
```

Or download it from [Releases](https://github.com/mithun-srinivasan/ditch-windows/releases/latest). The program is not code-signed yet, so Windows may show a SmartScreen warning.

**On Linux**, in a terminal:

```sh
curl -fsSL https://mithun-srinivasan.github.io/ditch-windows/install.sh | sh
```

It works on any distribution, on Intel, AMD and ARM processors, and needs no root. There are also [packages for Debian, Ubuntu, Arch and Scoop](docs/USER_GUIDE.md#packages).

## Try the demo

It runs the real program on made-up files, installs nothing, and deletes itself when you quit.

```powershell
irm https://mithun-srinivasan.github.io/ditch-windows/demo.ps1 | iex      # Windows
```

```sh
curl -fsSL https://mithun-srinivasan.github.io/ditch-windows/demo.sh | sh  # Linux
```

![The main menu of ditch-windows](media/tui-home.png)

## Move to Linux

```mermaid
flowchart LR
    subgraph win [Windows]
        a[Back up<br>to another drive] --> b[Verify]
    end
    subgraph lin [Linux]
        d[Install<br>ditch-windows] --> e[Preview] --> f[Restore]
    end
    b --> c[Install Linux] --> d
```

1. On Windows, run `ditch-windows` and choose a location **on another drive** or in the cloud. A backup on `C:` is erased with everything else.
2. Choose a passphrase and keep it somewhere other than this PC. **If you lose it, nobody can open the backup.**
3. Choose **Back up**, then **Verify**.
4. Install Linux, and ditch-windows on it.
5. Choose the same location, then **Restore**. You see a preview first, and nothing changes until you say yes.

## What comes along

| | On Linux | On a fresh Windows |
| --- | --- | --- |
| **Files** | Back in Documents, Pictures and so on, even if your Linux translates the names | Back in place |
| **Apps** | The same app from [Flathub](https://flathub.org) if there is one, and a checklist with suggestions for the rest | Installed by winget, and a checklist for the rest |
| **Wi-Fi** | Networks and passwords, added to NetworkManager | Added back |
| **Fonts** | Installed for you | Installed |
| **Theme** | Wallpaper, dark mode and accent color on GNOME and KDE Plasma; the wallpaper on Cinnamon | Applied |
| **Default apps** | A list of what you used | A checklist, because Windows only lets *you* change these |

It does **not** save browser passwords, licenses, drivers, app settings, or files that exist only in OneDrive.

## How your data is protected

- Backups are encrypted and deduplicated by [restic](https://restic.net). ditch-windows downloads a pinned version and checks its checksum.
- A restore keeps files that differ as `.bak`. Identical files are left alone.
- Wi-Fi passwords exist unencrypted only in a private temporary folder, which is overwritten and deleted right after use.
- Your passphrase is never written to disk.
- There is no telemetry. The program goes online to download restic, to install apps, and to reach your backup location if it is remote.

No backup tool deserves blind trust: keep a second copy of anything you cannot lose.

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

Help is welcome, and most of the code can be built and tested without Windows. Start with [CONTRIBUTING.md](CONTRIBUTING.md), or pick something from the [roadmap](docs/ROADMAP.md). Working with a coding agent? [AGENTS.md](AGENTS.md) is the protocol it follows.

## License

[MIT](LICENSE). Not affiliated with Microsoft, the Rust Project or the Rust Foundation.
