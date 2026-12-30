# How it works inside

ditch-windows is one Rust program. It decides what to save and how to put it back; it leaves storage and encryption to restic, and app installation to winget.

| File | Job |
| --- | --- |
| `src/main.rs` | Commands |
| `src/tui/` | Full-screen interface. `worker.rs` owns the engine on its own thread, `mod.rs` handles keys, `view.rs` only draws |
| `src/engine.rs` | Runs modules, stores and opens backups |
| `src/modules/` | One file per thing that can be saved |
| `src/restic.rs` | Finds, installs and runs restic |
| `src/restore_files.rs` | Puts files in place without losing existing ones |
| `src/platform.rs` | All registry and Windows API access |
| `src/demo.rs` | Made-up data for the demo and tests |

## A backup

1. Each module writes its data into a private temporary folder. A module that fails does not stop the others; the backup is marked `partial`.
2. Files and Wi-Fi go straight into their own restic snapshots, so large or secret data never sits in the temporary folder longer than needed.
3. `manifest.json` records every module's result, its snapshots, and a SHA-256 for each metadata file.
4. The folder is saved as a snapshot tagged `kind=metadata`. A backup exists once this snapshot does.

All snapshots of one backup share a `backup=<id>` tag. Tags are always queried as one comma-separated list, because restic treats repeated `--tag` options as "any of these".

## A restore

1. The metadata snapshot is unpacked and every hash is checked.
2. Each module's `preview` reads its data and describes the result. It must not write, and it must fail on unusable data, because `verify` uses it too.
3. After confirmation, `restore` runs for the selected modules.

Files are unpacked into a temporary folder, stripped of the old PC's permissions, and then moved into place. An existing file that differs is renamed to `.bak` first, and renamed back if the move fails.

## Rules worth keeping

- A repository is created only when restic says none exists (exit code 10), never because one could not be reached.
- Paths read from a backup go through `util::safe_join`.
- Windows tools are run by full path. Their translated output is never parsed for meaning.
- Registry access is limited to the values listed in `platform.rs`.

## Adding a module

Implement `Module` in a new file under `src/modules/`, add it to `all()`, `MODULE_NAMES` and `describe()`, and extend `scripts/windows-e2e.ps1` so CI restores it on a real Windows.
