# Working on this project

Instructions for coding agents, and a quick start for people. The [docs](docs/README.md) have the details; this page has what goes wrong when you do not know it.

## What this is

ditch-windows helps people move **from Windows to Linux**: it packs apps, Wi-Fi, fonts, theme and files on Windows into an encrypted backup, and unpacks them on Linux. Restoring a fresh Windows also works, but comes second. One Rust program does both. restic stores and encrypts; winget and Flatpak install apps.

## Never do this

- **Never run `backup`, `restore --apply` or `scripts/*-e2e.*` on someone's own computer.** They read personal files and Wi-Fi passwords, and change settings. Use `ditch-windows demo` and `cargo test`, or let CI do it.
- **Never weaken these rules**, which protect people's data:
  - Create a repository only when restic says there is none (exit code 10), not when it cannot be reached.
  - Paths from a backup go through `util::safe_join`.
  - `Module::preview` never writes, and fails on data that could not be restored.
  - An existing file that differs is kept as `.bak`, unless the user chose otherwise.
  - Secrets live in a `SecretDir`, never in logs or the manifest. The passphrase goes to restic through its environment, never on a command line.
  - On Linux, install only the *same* app. Suggest replacements.
- **Never break old backups.** Files in a backup, names of modules, commands, options, exit codes and settings are stable in 1.x. New fields need a default.
- **Never commit** passwords, real names of files or networks, or personal data.

## Commands

```sh
cargo run -- demo --interactive            # safe: made-up data in a temporary folder
cargo test                                 # needs restic 0.19 or newer
cargo clippy --all-targets -- -D warnings  # also rejects anything undocumented
cargo fmt
```

Some tests download things or install software. They only run when `CI` is set, so do not set it on your own computer.

## Where things are

| Path | What |
| --- | --- |
| `src/engine.rs` | Start here. Runs modules, makes and opens backups |
| `src/modules/` | One file for each thing that can be saved |
| `src/platform.rs`, `src/platform_linux.rs` | Everything that differs by system, with the same functions in both |
| `src/modules/linux_apps.tsv` | Which Windows app is which Flathub app |
| `src/tui/` | `mod.rs` has state and keys, `view.rs` draws, `worker.rs` runs the engine on its own thread |
| `src/lang/` | Translations. The English text is the key |
| `tests/engine.rs`, `tests/linux.rs`, `tests/windows.rs` | The real program and the real restic |
| `site/` | The website, without a build step. `site-src/logo.py` draws the logo |
| `media/` | Posters and screenshots. `media/make.py` draws them |
| `packaging/` | Debian, Arch and Scoop |

## How to change something

1. Read the module you change, and [Architecture](docs/ARCHITECTURE.md) if you change how parts work together.
2. Make the smallest change that solves the problem. Prefer the standard library to a new dependency.
3. Add a test that fails without the change.
4. Update the documentation in the same commit. These belong together:

| If you change | Also change |
| --- | --- |
| a command, option or setting | `docs/USER_GUIDE.md` |
| what is stored in a backup | `docs/BACKUP_FORMAT.md` |
| what is saved or restored | tables in `README.md` and `docs/USER_GUIDE.md`, boxes in `site/site.js` |
| a text in the interface | every file in `src/lang/`. A test lists what is missing |
| a text on the website | `site/lang.js`, under the same `data-t` key |
| a function in `platform.rs` | the same one in `platform_linux.rs` |
| a larger decision | `docs/DESIGN_DECISIONS.md` |

[Adding a module](docs/DEVELOPMENT.md#add-a-module), [matching an app](docs/DEVELOPMENT.md#match-another-app) and [translating](docs/DEVELOPMENT.md#translate) are explained step by step.

## Style

- **Comments** say why, not what. Every item has a doc comment. In `src/main.rs`, those are also the `--help` texts.
- **Messages** are for people who are not experts: say what happened and what to do next, in plain words.
- **Errors** use `anyhow` with context. Add a typed error only if a caller acts on it.
- **Interface colors** come from the constants in `view.rs`. A test checks that text is readable.
- **Website:** Rust yellow, purple and orange, the fonts in `site/fonts`, and no trackers or outside scripts.
- **Claims** about what works must be true. Say what has not been tested.

## Good to know

- `cfg!(windows)` picks behavior while running, `#[cfg(windows)]` decides what is compiled. Code for one system is only checked when it is built there, so wait for both test jobs.
- Files from Windows come back writable by everyone. `restic.rs` corrects that on Linux.
- Output of Windows tools is translated. Trust exit codes and files, not sentences.
- `grep -q` after a pipe can fail at random in scripts with `pipefail`. Write to a file first.
- A push to `main` publishes the website, and a release if the version in `Cargo.toml` is new. See [Release](docs/DEVELOPMENT.md#release).
