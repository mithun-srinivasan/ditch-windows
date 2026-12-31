# Architecture

How ditch-windows works inside, for people who want to change it. If you only want to use it, read the [user guide](USER_GUIDE.md).

1. [The big picture](#the-big-picture)
2. [The parts](#the-parts)
3. [What a backup is made of](#what-a-backup-is-made-of)
4. [Making a backup](#making-a-backup)
5. [Restoring](#restoring)
6. [Putting files in place](#putting-files-in-place)
7. [The full-screen interface](#the-full-screen-interface)
8. [Stopping and failing](#stopping-and-failing)
9. [Protecting secrets](#protecting-secrets)
10. [Rules worth keeping](#rules-worth-keeping)

## The big picture

ditch-windows is one Rust program. It decides *what* to save and *how* to put it back. It packs on Windows and unpacks on Linux, or on a fresh Windows. Proven tools do the heavy work: [restic](https://restic.net) stores and encrypts, and Flatpak or winget installs apps.

```mermaid
flowchart LR
    subgraph win [Windows]
        state[(Files, registry<br>and Windows tools)] --> pack[ditch-windows<br>backup]
    end
    repo[(Encrypted repository<br>USB drive, S3, rclone, SFTP)]
    subgraph lin [Linux]
        unpack[ditch-windows<br>restore] --> desk[(Files, NetworkManager,<br>Flatpak, desktop settings)]
    end
    subgraph fresh [Fresh Windows]
        again[ditch-windows<br>restore] --> state2[(Files, registry,<br>winget)]
    end
    pack -->|restic| repo
    repo -->|restic| unpack
    repo -->|restic| again
```

The program goes online for three things only: to download restic once, to install apps, and to reach the repository when it is remote.

## The parts

Both front ends drive the same engine. The engine knows nothing about fonts or Wi-Fi; it runs a list of modules that each know one thing.

```mermaid
flowchart TD
    subgraph front [Front ends]
        main["main.rs<br>commands"]
        tui["tui/<br>full-screen interface"]
    end
    engine["engine.rs<br>runs modules, stores and opens backups"]
    subgraph mods ["modules/"]
        direction LR
        apps[apps] ~~~ defaults[default_apps] ~~~ wifi[wifi]
        fonts[fonts] ~~~ theme[theme] ~~~ files[files]
    end
    demo["demo.rs<br>made-up modules"]
    place["restore_files.rs<br>places files safely"]
    restic["restic.rs<br>runs restic"]
    platform["platform.rs, platform_linux.rs<br>everything that differs by system"]
    proc["proc.rs<br>runs programs"]

    main --> engine
    tui --> engine
    engine --> mods
    engine --> demo
    engine --> restic
    mods --> place
    mods --> restic
    mods --> platform
    mods --> proc
    restic --> proc
```

| File | Job |
| --- | --- |
| `src/main.rs` | The command line |
| `src/tui/mod.rs` | State of the full-screen interface, and what each key does |
| `src/tui/view.rs` | Draws that state and never changes it |
| `src/tui/worker.rs` | Owns the engine on a second thread |
| `src/engine.rs` | Runs modules, makes, lists, opens and verifies backups |
| `src/modules/` | One file for each thing that can be saved |
| `src/manifest.rs` | The record stored with each backup |
| `src/restic.rs` | Finds, installs and runs restic, and explains its errors |
| `src/restore_files.rs` | Puts files in place without losing existing ones |
| `src/platform.rs` | Every registry and Windows API access |
| `src/platform_linux.rs` | The same functions for Linux: folders, fonts and desktop settings |
| `src/modules/flatpak.rs` | Matches Windows apps to Flathub, using `linux_apps.tsv` |
| `src/lang/` | Translations of the full-screen interface |
| `src/proc.rs` | Runs other programs, with streamed output and a way to stop them |
| `src/config.rs`, `src/storage.rs`, `src/paths.rs` | Settings, backup locations, and where things are stored |
| `src/demo.rs` | Made-up data for the demo and the tests |
| `src/util.rs` | Hashing, safe paths, atomic writes, formatting |

`platform.rs` is the only file that contains `unsafe` code or Windows calls. Everything else is the same program on both systems.

### The two types to know

```mermaid
classDiagram
    class Engine {
        restic: Restic
        config: Config
        profile: Profile
        home: PathBuf
        modules: Vec~Module~
        sink: Sink
        ask: Option~Ask~
        backup(enabled) Manifest
        list() Vec~BackupInfo~
        open(id) OpenBackup
        preview(backup) Vec~ModulePreview~
        restore(backup, selected) Vec~Outcome~
        verify(id, read_data)
    }
    class Module {
        <<trait>>
        name() str
        backup(engine, id, dir) Captured
        preview(engine, dir, status) ModulePreview
        restore(engine, dir, status) Restored
    }
    Engine "1" o-- "many" Module : runs
    Module <|.. Apps
    Module <|.. DefaultApps
    Module <|.. Wifi
    Module <|.. Fonts
    Module <|.. ThemeModule
    Module <|.. Files
    Module <|.. Sample : demo
```

Everything the engine needs is passed in: folders, modules, where events go, and whom to ask. The demo and the tests use that to run the real engine and the real restic in a temporary folder.

## What a backup is made of

One backup is one to three restic snapshots that share a tag. Large and secret data get snapshots of their own.

```mermaid
flowchart LR
    subgraph backup [One backup]
        meta["<b>kind=metadata</b><br>manifest.json<br>modules/winget/…<br>modules/fonts/…<br>modules/theme/…"]
        files["<b>kind=files</b><br>your folders"]
        wifi["<b>kind=wifi</b><br>networks and passwords"]
    end
    meta -. "names the snapshot of" .-> files
    meta -. "names the snapshot of" .-> wifi
```

`manifest.json` says how each module did, which snapshots belong to it, and the SHA-256 of every metadata file. **A backup exists once its metadata snapshot exists**, and that one is written last. Whatever goes wrong before leaves no half-finished backup in the list.

The [backup format](BACKUP_FORMAT.md) describes every file.

## Making a backup

```mermaid
sequenceDiagram
    actor You
    participant E as Engine
    participant M as Each module
    participant R as restic

    You->>E: back up
    E->>R: does a repository exist?
    opt none yet
        E->>R: create it
    end
    E->>E: create a private folder
    loop every enabled module
        E->>M: backup(folder)
        opt files and Wi-Fi
            M->>R: save as its own snapshot
        end
        M-->>E: what was saved, and warnings
        E->>E: hash the module's files
    end
    E->>E: write manifest.json
    E->>R: save the folder, tagged kind=metadata
    Note over E,R: The backup exists from here on
    E->>E: delete the private folder
    E-->>You: report
```

A module that fails does not stop the others. The failure is recorded, the backup is marked `partial`, and the command returns exit code 3. If *every* module fails, nothing is saved.

## Restoring

```mermaid
sequenceDiagram
    actor You
    participant E as Engine
    participant R as restic
    participant M as Selected modules
    participant PC as This PC

    You->>E: open a backup
    E->>R: unpack its metadata snapshot
    E->>E: check every hash
    alt something changed
        E-->>You: "this backup is damaged"
    else intact
        E->>M: preview()
        M-->>You: what would happen
        Note over You,PC: Nothing has been changed yet
        You->>E: yes
        loop every selected module
            E->>M: restore()
            M->>PC: put it back
            M-->>E: notes and warnings
        end
        E-->>You: report
    end
```

`preview` has two jobs. It tells you what a restore would do, and `verify` uses it to find out whether a backup is usable. So it must never write, and it must fail when the data is unusable.

What each module uses:

| Module | Saves with | Restores on Linux with | Restores on Windows with |
| --- | --- | --- | --- |
| `winget` | `winget export`, registry | `flatpak install`, and a checklist | `winget import`, and a checklist |
| `default-apps` | registry | a list | a checklist, because Windows guards these settings with a hash |
| `wifi` | `netsh wlan export` | `nmcli connection add` | `netsh wlan add` |
| `fonts` | registry, font folders | copies the file, runs `fc-cache` | copies the file, registers it |
| `theme` | registry | `gsettings` or the `plasma-apply-…` tools | registry, wallpaper API |
| `files` | restic | restic, then [moves into place](#putting-files-in-place) | the same |

### Crossing over to Linux

A backup holds what Windows said, in Windows' words. The translation happens while restoring, so old backups benefit when it gets better.

```mermaid
flowchart LR
    id["VideoLAN.VLC<br>Microsoft.Office<br>Some.Tool"] --> cat{In linux_apps.tsv?}
    cat -->|same app| inst[Install from Flathub]
    cat -->|replacement| sug[Suggest it<br>in the checklist]
    cat -->|no| list[Put it on<br>the checklist]
```

- **Apps:** only the *same* app is installed. A replacement such as LibreOffice is your decision.
- **Files:** Windows has no Unix permissions, so restic would bring files back writable by everyone. `restic.rs` gives them the usual ones, writable only by you.
- **Folders:** `Documents` may be called `Dokumente`. `platform_linux.rs` reads the real name from `user-dirs.dirs`.
- **Wi-Fi:** the Windows profile is translated to NetworkManager's settings. Kinds of security that cannot be translated are reported.

## Putting files in place

Files are never unpacked over your own. They go to a private folder first and lose the old PC's permissions there, because the old account does not exist anymore. A file that restic could not finish is removed there and reported, and the rest of its folder goes on. Then each file is moved into place:

```mermaid
flowchart TD
    start([A file from the backup]) --> exists{Is there a file<br>with this name?}
    exists -->|no| move[Move it into place]
    exists -->|yes| same{Same contents?}
    same -->|yes| leave([Leave it alone])
    same -->|no| mode{conflict_mode}
    mode -->|skip| keep([Keep the existing file])
    mode -->|ask_per_item| ask{Your answer}
    ask -->|no| keep
    ask -->|yes| bak
    mode -->|overwrite_keep_bak| bak[Rename the existing file<br>to a free .bak name]
    bak --> move
    move --> ok{Did it work?}
    ok -->|yes| done([Restored])
    ok -->|no| back[Rename .bak back] --> report([Report it, go on with the next file])
```

One file that cannot be written does not stop the rest.

## The full-screen interface

Backups take minutes, and a frozen window looks broken. So the work happens on a second thread, and the two threads only exchange messages:

```mermaid
flowchart LR
    subgraph ui [Main thread]
        keys[Keys] --> app["App<br>all state"]
        app --> view["view.rs<br>draws"]
    end
    subgraph bg [Worker thread]
        worker["worker.rs"] --> engine[Engine]
    end
    app -->|"Job: Unlock, Backup, Open, Restore, Verify…"| worker
    worker -->|"Msg: Event, Ask, Opened, Finished, Failed…"| app
```

When a restore has a question about a file, it sends `Msg::Ask` with a one-time channel and waits on it. If the interface is gone, the channel closes, which counts as "keep my file".

The screens, and how they lead to each other:

```mermaid
stateDiagram-v2
    [*] --> Location: first start
    [*] --> Passphrase: location known
    Location --> Passphrase
    Passphrase --> Busy
    Busy --> Passphrase: wrong, or new repository
    Busy --> Home: opened
    Home --> PickBackup: b
    Home --> Backups: r
    Home --> Busy: v
    Home --> Settings: s
    Home --> Help: ?
    PickBackup --> Busy: enter
    Backups --> Busy: enter
    Busy --> Restore: preview ready
    Restore --> Busy: enter, then y
    Busy --> Report: finished or failed
    Report --> Home
    Settings --> Location: change location
    Settings --> Home
    Help --> Home
    Home --> [*]: q
```

## Stopping and failing

**Stopping.** Ctrl+C, or Esc in the interface, sets one flag. `proc::run` looks at it at least every 100 ms and ends the program it is waiting for. The error `Cancelled` then travels up, and temporary folders delete themselves on the way out. Folders left by a crash or power cut are removed the next time a backup is made or opened: Wi-Fi passwords once they are a day old, and everything else after a week, because a first backup to the cloud can take days.

**Failing.** Functions return `anyhow::Result` with a sentence for people. A typed error exists only where callers act on the difference:

| Error | What happens |
| --- | --- |
| `ResticError::WrongPassphrase` | You are asked again |
| `ResticError::NoRepository` | A backup creates one; other commands stop |
| `ResticError::NotInstalled` | restic is downloaded and checked |
| `proc::Cancelled` | Reported as stopped, not as a failure |

## Protecting secrets

```mermaid
flowchart LR
    subgraph trusted [While running]
        pass["Passphrase<br>in memory only"]
        tmp["Wi-Fi passwords<br>private folder, zeroed after use"]
    end
    subgraph disk [On disk]
        plain["Config, logs, records<br>no passwords"]
    end
    subgraph outside [Outside]
        repo[("Repository<br>encrypted by restic")]
    end
    pass -->|environment of the restic process| repo
    tmp -->|encrypted| repo
```

- The passphrase is handed to restic through its environment. A command line could be read by other programs.
- `SecretDir` holds exported Wi-Fi profiles. It overwrites them with zeros before deleting them. On an SSD that is a best effort, as [SECURITY.md](../SECURITY.md) explains.
- The downloaded restic is only installed when its SHA-256 matches the one built into the program.
- `nmcli` only takes Wi-Fi passwords as arguments, so on Linux another program could see one for a moment while its network is added.
- Tools that come with Windows are run by their full path, so a lookalike elsewhere is never started.

## Rules worth keeping

- **Create a repository only when restic says there is none** (exit code 10), never because one could not be reached. Otherwise a network problem could hide your backups behind a new, empty repository.
- **Paths from a backup go through `util::safe_join`**, which refuses anything that would leave the target folder.
- **Never act on translated output.** Windows speaks many languages, so exit codes and files decide, not sentences. The one exception, winget's list of unknown apps, relies only on the colon.
- **Ask restic for tags in one list.** `--tag a,b` means both; `--tag a --tag b` means either, which is how v0.1 could open the wrong backup.
- **Touch only the registry values listed in `platform.rs`.**
- **Install only the same app on Linux.** Suggest everything else.

The reasons behind the larger choices are in [design decisions](DESIGN_DECISIONS.md).
