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

The parts you need most. [Every file and its job](docs/FILES.md) has the rest.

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
| `style.css`, `site.js` or `lang.js` in `site/` | its `?v=` in `site/index.html`. A test says what to write |
| a function in `platform.rs` | the same one in `platform_linux.rs` |
| a larger decision | `docs/DESIGN_DECISIONS.md` |

[Adding a module](docs/DEVELOPMENT.md#add-a-module), [matching an app](docs/DEVELOPMENT.md#match-another-app) and [translating](docs/DEVELOPMENT.md#translate) are explained step by step.

## Protocol

Follow this for every task. The person says a command, or something that means the same, and you run all of its steps without being reminded.

| Command | When | What it does |
| --- | --- | --- |
| *(none)* | After **every** change | [Finish](#finish) |
| `sync docs` | The docs may be out of date | [Sync docs](#sync-docs) |
| `review` | Before a release, or when asked | [Review](#review) |
| `release` | There is something new for users | [Release](#release) |
| `fix` + a report | Somebody found a bug | [Fix](#fix) |
| `add app` + a name | A Windows app should be matched | [Add an app](#add-an-app) |
| `add language` + a name | A translation is wanted | [Add a language](#add-a-language) |
| `redraw` | The logo or the interface changed | [Redraw](#redraw) |

### What you may decide

| Do it | Ask first |
| --- | --- |
| Fix, test, document, commit | Anything that could lose data or break old backups |
| Correct wrong documentation | A new dependency, or removing a feature |
| Push, if the person works that way | Publishing a release, unless `release` was the request |
| | Posting, sending or signing up anywhere in the person's name |
| | Changing files in `.github/workflows/`, which decide what is published |

### Finish

1. **Comment.** A doc comment on every item. In a long function, a line for each step that is not obvious. Say why, not what. Delete comments that are no longer true.
2. **Document.** Update what belongs together, as listed [above](#how-to-change-something). Read the paragraph around it, and rewrite it if it no longer reads well.
3. **Map.** Add new files to `docs/FILES.md`, and remove deleted ones.
4. **Check.** Run `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test`. If you cannot, push and read the result of CI.
5. **Report**, as described [below](#how-to-report).

*Done when* every check passes and no sentence in the docs is false because of the change.

### Sync docs

1. Compare each guide with what it describes: commands and options with `src/main.rs`, settings with `src/config.rs`, stored files with `src/modules/`, tests and CI with `.github/workflows/`, keys with `src/tui/mod.rs`.
2. Search for claims that age: "not yet", "for now", "new", version numbers, counts such as the number of apps, and lists of what is untested.
3. Correct what is wrong. Leave alone what is right: do not rewrite for the sake of it.
4. Render the Mermaid diagrams that you changed, and look at them.
5. [Finish](#finish).

*Done when* you can name what was wrong, or say that you compared everything and found nothing.

### Review

1. Read the changes since the last release: `git log --stat $(git describe --tags --abbrev=0)..`
2. Go through the rules under [Never do this](#never-do-this), one by one.
3. Use the program as a newcomer would: a wrong passphrase, a missing drive, a full disk, no internet, a folder that exists already.
4. List what you found, worst first. For each: what happens, to whom, and the fix. No finding without a concrete case.

*Done when* every serious finding is fixed or has an issue.

### Release

1. [Review](#review), then [sync docs](#sync-docs).
2. Choose the version: fixes raise the last number, new features the middle one.
3. Raise it in `Cargo.toml` and `Cargo.lock`, and write `docs/releases/vX.Y.Z.md` for users: what is new for them, what is not tested, how to update.
4. Push, and wait for CI. Nothing is released if a check fails. Never skip one to get a release out.
5. Run `packaging/release.sh X.Y.Z`, and commit `packaging/`.
6. Look at the release page and the website, and check that the install commands give the new version.

*Done when* a stranger can install the new version with one command.

### Fix

1. Find out what really happens. Ask for the log if you need it, and never for private files.
2. Write a test that fails because of the bug.
3. Fix the cause, in the one place where it belongs. Look for the same mistake elsewhere.
4. [Finish](#finish), and thank the person who reported it.

*Done when* the new test passes, and you can explain the cause in two sentences.

### Add an app

1. Look up the winget id and the Flathub id. Check that both exist, by opening them.
2. Decide: is it the *same* app? If not, add its name in the third column, so that it is only suggested.
3. Add the line to `src/modules/linux_apps.tsv`, in alphabetical order. Correct the number of apps where the docs mention it.
4. [Finish](#finish).

### Add a language

1. Follow [Translate](docs/DEVELOPMENT.md#translate) for the program, and add the language to `site/lang.js` and to the menu in `site/index.html`.
2. Look at the page on a phone and a computer: long words break layouts.
3. Say in the commit whether a speaker has checked it. Do not claim it if nobody has.
4. [Finish](#finish).

### Redraw

1. Edit `site-src/logo.py`, never the `.svg` files, and run it.
2. Run `site-src/icon.py`, and then `media/make.py` with the preview from CI.
3. Look at every picture at the size it is used, on light and on dark.
4. [Finish](#finish).

### How to report

Short, and for somebody who has not followed along:

- what is different now, in one or two sentences
- what you checked, and how
- what you did **not** check, or are not sure about
- what the person has to do, if anything

Never call something done, tested or live before you have seen it.

### Keep the protocol alive

When something goes wrong that a step here would have prevented, add that step. When a step can become a test, write the test in `tests/docs.rs` and shorten the step. When a step no longer helps, delete it.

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
- If only the Website job fails, do not rerun that job: it uploads the site twice, and the deploy step refuses two copies. Start a new run by pushing. The website that is live stays up meanwhile.
