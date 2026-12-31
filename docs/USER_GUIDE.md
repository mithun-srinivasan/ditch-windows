# User guide

- [Install, update, remove](#install-update-remove)
- [Move to Linux](#move-to-linux)
- [What to expect on Linux](#what-to-expect-on-linux)
- [Or: a fresh Windows](#or-a-fresh-windows)
- [Choose where backups go](#choose-where-backups-go)
- [Choose what is saved](#choose-what-is-saved)
- [Commands](#commands)
- [Run it from a script](#run-it-from-a-script)
- [Settings](#settings)
- [When something goes wrong](#when-something-goes-wrong)

## Install, update, remove

**On Windows** 10 or 11, on an Intel, AMD or ARM processor. In PowerShell:

```powershell
irm https://mithun-srinivasan.github.io/ditch-windows/install.ps1 | iex
```

The script downloads the latest release, compares its checksum, and puts the program in `%LOCALAPPDATA%\Programs\ditch-windows`. It needs no administrator rights. Run it again to update.

You can also download the zip from [Releases](https://github.com/mithun-srinivasan/ditch-windows/releases/latest). The program is not code-signed yet, so Windows may show a SmartScreen warning for it.

**On Linux**, on an Intel, AMD or ARM processor. In a terminal:

```sh
curl -fsSL https://mithun-srinivasan.github.io/ditch-windows/install.sh | sh
```

The script downloads the latest release, compares its checksum, and puts the program in `~/.local/bin`. It needs no root. Run it again to update. The program is a single file that runs on any distribution. restic is downloaded when it is needed. That uses `curl` and `bzip2`, which most distributions have.

To remove it on Linux, delete `~/.local/bin/ditch-windows` and `~/.config/ditch-windows`. To remove it on Windows, delete that program folder and `%APPDATA%\ditch-windows`. Your backups stay where they are.

**Try it first.** This runs everything on made-up data. It installs nothing, does not read or change anything of yours, and deletes itself when you quit:

```powershell
irm https://mithun-srinivasan.github.io/ditch-windows/demo.ps1 | iex      # Windows
```

```sh
curl -fsSL https://mithun-srinivasan.github.io/ditch-windows/demo.sh | sh  # Linux
```

If ditch-windows is installed already, `ditch-windows demo --interactive` does the same.

### Packages

**Debian, Ubuntu, Linux Mint, Pop!_OS.** Download the `.deb` for your processor from [Releases](https://github.com/mithun-srinivasan/ditch-windows/releases/latest), then install it with `apt`:

```sh
sudo apt install ./ditch-windows_*_amd64.deb
```

**Arch Linux, Manjaro, EndeavourOS.** Build the package from this repository:

```sh
git clone --depth 1 https://github.com/mithun-srinivasan/ditch-windows
cd ditch-windows/packaging/arch
makepkg -si
```

**Scoop**, on Windows:

```powershell
scoop install https://raw.githubusercontent.com/mithun-srinivasan/ditch-windows/main/packaging/scoop/ditch-windows.json
```

The packages for Debian do not update themselves. Install the new one over the old one.

## Move to Linux

```mermaid
flowchart LR
    subgraph old [Windows]
        a[Back up<br>to another drive] --> b[Verify]
    end
    subgraph new [Linux]
        d[Install<br>ditch-windows] --> e[Choose the<br>same location] --> f[Preview] --> g[Restore]
    end
    b --> c[Install<br>Linux] --> d
```

**On Windows**

1. Run `ditch-windows` and choose a location **on another drive** or in the cloud. A backup on `C:` is erased with everything else.
2. Choose a passphrase, and keep it somewhere other than this PC. **If you lose it, nobody can open the backup.**
3. Choose **Back up**, then **Verify**. Read the report: `partly` or `FAILED` means that something is missing.
4. Copy anything that is [not saved](#what-is-not-saved).

**On Linux**

5. Install Linux and ditch-windows, and plug in the drive.
6. The location is filled in if the backup is found on a plugged-in drive. Otherwise, type where the drive is, usually below `/media` or `/run/media`. For cloud storage, type the same as on Windows.
7. Choose **Restore** and look at the preview. Nothing changes until you say yes.
8. Work through the checklists in `~/.config/ditch-windows/restored`.

No backup tool deserves blind trust. Keep a second copy of anything you cannot lose, and keep the backup until you are settled in.

## What to expect on Linux

| | What happens | What it needs |
| --- | --- | --- |
| **Files** | They go to the matching folders, even if those are called `Dokumente` or `Descargas`. Only you can change them | Nothing |
| **Apps** | If the *same* app is on Flathub, it is installed for your user. Otherwise it goes on a checklist, with a replacement if we know a good one | [Flatpak](https://flathub.org/setup) |
| **Wi-Fi** | Home networks are added with their passwords. Networks you know already are left alone. Company networks with a user name, and old ones with WEP, have to be set up by hand | NetworkManager |
| **Fonts** | They are copied to `~/.local/share/fonts` | Nothing |
| **Theme** | GNOME and Plasma get the wallpaper, dark or light mode, and the closest accent color. Cinnamon gets the wallpaper. The report says what your desktop could not take over | One of these desktops |
| **Default apps** | You get a list of what you used | Nothing |

If something is missing, only that part is skipped. Set it up, then restore again with `--only`, for example `--only winget` for the apps. What is there already is not added twice, and a checklist that you worked on is kept as `.bak`.

The list of matching apps is [a simple text file](../src/modules/linux_apps.tsv). Is one of yours missing? [Tell us](https://github.com/mithun-srinivasan/ditch-windows/issues).

On Linux, ditch-windows can only back up files. It is made for moving in, not as a backup tool for Linux.

## Or: a fresh Windows

The same backup works if you stay. Reinstall Windows, install ditch-windows, choose the same location, and restore. Apps then come from winget, and Wi-Fi, fonts and theme go back to where Windows keeps them.

## Choose where backups go

| Type this | To use |
| --- | --- |
| `E:` | The folder `ditch-windows-repo` on that drive, on Windows |
| `D:\Backups\my-pc` | Any folder on Windows |
| `/run/media/me/USB/ditch-windows-repo` | The same on Linux |
| `s3:s3.amazonaws.com/bucket/folder` | S3 or compatible storage |
| `rclone:remote:path` | Anything [rclone](https://rclone.org) supports, such as Google Drive |
| `sftp:user@host:/path` | A server |

`rest:`, `b2:`, `azure:`, `gs:` and `swift:` locations are passed to restic as they are. For credentials, use [restic's own settings](https://restic.readthedocs.io/en/stable/030_preparing_a_new_repo.html).

One repository can hold backups of several PCs. The list shows which PC each backup came from.

## Choose what is saved

| | Saved | How it comes back on Windows |
| --- | --- | --- |
| **Apps** (`winget`) | What winget can reinstall, and a list of the rest | winget installs the latest versions; the rest is a checklist |
| **Default apps** (`default-apps`) | Which app opens what | A checklist, because Windows only lets *you* change these |
| **Wi-Fi** (`wifi`) | Networks and passwords | Added back, ready to connect |
| **Fonts** (`fonts`) | Fonts that did not come with Windows | Installed and registered |
| **Theme** (`theme`) | Wallpaper, accent color, light or dark mode | Applied |
| **Files** (`files`) | Documents, Desktop, Pictures and Downloads, or the folders you choose | Put back in place |

Folders that Windows moved, for example into OneDrive, are found on both PCs. For Linux, see [what to expect](#what-to-expect-on-linux).

### What is not saved

- Browser passwords and bookmarks: use your browser's sync
- Licenses and activation keys
- Drivers
- Settings inside your apps
- Files that exist only in OneDrive, because they are already online
- Links. The files they point to are saved if they are in one of your folders

### Administrator or not?

This is about Windows. On Linux, run ditch-windows as your normal user, never with `sudo`.

| | Without | As administrator |
| --- | --- | --- |
| Files that other apps have open | Reported as not saved | Saved |
| Wi-Fi passwords | Windows may hold some back | All |
| Fonts | Installed for you | Installed for everyone, if they were before |
| Wi-Fi networks | Added for you | Added for everyone |

## Commands

Everything in the full-screen interface also works as a command.

| Command | What it does |
| --- | --- |
| `ditch-windows` | Opens the full-screen interface |
| `ditch-windows setup --repo E:` | Gets restic and sets where backups go |
| `ditch-windows backup` | Backs up this PC |
| `ditch-windows list` | Lists backups, newest first |
| `ditch-windows restore [ID]` | Previews a restore. Changes nothing |
| `ditch-windows restore [ID] --apply` | Shows the preview, asks, and restores |
| `ditch-windows verify [ID]` | Checks a backup for damage |
| `ditch-windows config show` | Shows the settings |
| `ditch-windows config path` | Shows where the config file is |
| `ditch-windows config init --repo E:` | Writes a config file with the default settings |
| `ditch-windows demo` | Runs a backup and a restore on made-up data |

Without an `ID`, the newest backup is used. The first few characters of an id are enough, as long as only one backup starts with them.

| Option | For | Meaning |
| --- | --- | --- |
| `--repo LOCATION` | most commands | Use another location this time |
| `--only files,wifi` | `backup`, `restore` | Only these parts |
| `--profile NAME` | `backup` | Another profile from the config file |
| `--yes` | `restore --apply` | Do not ask |
| `--read-data` | `verify` | Read back every stored byte. Slow, and the most thorough |
| `--no-download` | `setup` | Fail when restic is missing |
| `--interactive` | `demo` | Open the full-screen interface |
| `--apply` | `demo` | Restore as well |

### Keys

| Key | Does |
| --- | --- |
| Arrows, or `j` and `k` | Move |
| Enter | Choose |
| Space | Turn an item on or off |
| `a` | All or none |
| `b` `r` `v` `s` `?` | In the main menu: back up, restore, verify, settings, help |
| Esc | Back, or stop what is running |
| `q` | Quit |

## Run it from a script

Set `RESTIC_PASSWORD`, or put the passphrase in a file and set `RESTIC_PASSWORD_FILE` to its path:

```powershell
$env:RESTIC_PASSWORD_FILE = "$HOME\backup-passphrase.txt"
ditch-windows backup --only files
if ($LASTEXITCODE -eq 3) { Write-Warning 'Something was left out' }
```

Anyone who can read that file can open your backups, so protect it.

| Exit code | Meaning |
| --- | --- |
| `0` | Everything worked |
| `1` | It failed |
| `2` | The command was typed wrong |
| `3` | It finished, but something was left out |

| Variable | Meaning |
| --- | --- |
| `RESTIC_PASSWORD`, `RESTIC_PASSWORD_FILE` | The passphrase, or a file that contains it |
| `DITCH_WINDOWS_HOME` | Keep settings, logs and records here instead of `%APPDATA%\ditch-windows` or `~/.config/ditch-windows` |
| `DITCH_RESTIC_BINARY` | Use this restic. Version 0.19 or newer |
| `DITCH_DEMO_DIR` | Run the demo in this folder and keep it |

## Settings

The interface covers the common settings. For the rest, edit the file that `ditch-windows config path` shows:

```yaml
repo_url: E:\ditch-windows-repo
default_profile: daily
profiles:
  daily:
    enabled_modules: [winget, default-apps, wifi, fonts, theme, files]
    include_globs: [Documents, Desktop, Pictures, Downloads, source/repos]
    exclude_globs: ['**/node_modules/**', '**/*.tmp']
conflict_mode: overwrite_keep_bak
verify_after_backup: false
pin_app_versions: false
language: de
```

| Setting | Meaning |
| --- | --- |
| `repo_url` | Where backups go |
| `restic_path` | A restic to use instead of looking for one |
| `default_profile` | The profile used when you name none |
| `enabled_modules` | What to save, by the names in [the table above](#choose-what-is-saved) |
| `include_globs` | Folders to save, relative to your home folder |
| `exclude_globs` | What to leave out, as [restic patterns](https://restic.readthedocs.io/en/stable/040_backup.html#excluding-files) |
| `conflict_mode` | What to do with an existing file that differs: `overwrite_keep_bak` restores it and keeps yours as `.bak`, `skip` keeps yours, `ask_per_item` asks |
| `verify_after_backup` | Check the repository after every backup |
| `pin_app_versions` | Install the versions from the backup instead of the latest. Windows only |
| `language` | Language of the full-screen interface: `en`, `de`, `es` or `fr`. Without it, the language of your system is used |

The commands, the log, and details that come from the modules are in English.

A mistake in the file is reported when the program starts. Nothing runs with settings that make no sense.

## When something goes wrong

Logs are in `%APPDATA%\ditch-windows\logs` or `~/.config/ditch-windows/logs`, one file per day.

| You see | What to do |
| --- | --- |
| `Linux has no drive letters` | Type the folder of the drive instead, such as `/media/me/USB`. Your file manager shows it |
| `There is no backup here` | Open the drive in your file manager first, so that Linux makes it available |
| `that passphrase does not open this repository` | Check Caps Lock and the keyboard layout. A lost passphrase cannot be recovered |
| `there is no backup repository at … yet` | Check that the drive is plugged in and has the same letter as before |
| `another backup is using this repository` | Wait for it. If nothing is running, try again: a lock left by a crash is removed automatically |
| `this backup is damaged` | Choose an older backup, then run `ditch-windows verify --read-data` |
| `… could not be read … run as administrator` | Close the apps that have the files open, or run as administrator |
| `winget was not found` | Install *App Installer* from the Microsoft Store |
| `Flatpak is not installed` | Follow [flathub.org/setup](https://flathub.org/setup), then restore with `--only winget` |
| `NetworkManager was not found` | Your system uses something else for Wi-Fi. Add the networks by hand |
| `only GNOME, KDE Plasma and Cinnamon can be set up` | The message says where your wallpaper is. Set it in your desktop's settings |
| winget reports that some apps were not installed | Run the restore again with `--only winget`. Apps that are there already are skipped |
| `could not download restic` | Check your connection, or install [restic](https://restic.net) yourself |
| The accent color looks old after a restore | Sign out and in again |
| SmartScreen warns about the program | It is not code-signed yet. Compare the download with `SHA256SUMS` on the release page |

Still stuck? [Open an issue](https://github.com/mithun-srinivasan/ditch-windows/issues), and see [what to include](../CONTRIBUTING.md#report-a-bug).
