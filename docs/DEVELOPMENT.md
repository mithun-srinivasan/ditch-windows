# Development guide

Everything you need to change ditch-windows and be sure it still works.

- [Set up](#set-up)
- [Find your way around](#find-your-way-around)
- [Test](#test)
- [Add a module](#add-a-module)
- [Match another app](#match-another-app)
- [Translate](#translate)
- [Conventions](#conventions)
- [Continuous integration](#continuous-integration)
- [Release](#release)

## Set up

You need [Rust](https://rustup.rs) 1.88 or newer and [restic](https://restic.net) 0.19 or newer. On Windows, `cargo run -- setup` downloads restic. Elsewhere, install it with your package manager.

```sh
git clone https://github.com/mithun-srinivasan/ditch-windows
cd ditch-windows
cargo run -- demo --interactive
```

You do not need Windows for most work. On Linux, the engine, the interface, the demo, the tests and restoring all run; only saving needs Windows. With Docker, you need neither Rust nor restic:

```sh
docker build -t ditch-windows-demo .
docker run --rm -it ditch-windows-demo demo --interactive
```

> [!WARNING]
> `cargo run -- backup` and `restore --apply` work on **your real PC**. While developing, stay with `demo` and `cargo test`.

## Find your way around

[Every file and its job](FILES.md) is a map of the project. The files marked with a star are the ones to read first. It takes about an hour, after [Architecture](ARCHITECTURE.md) up to "Restoring".

Every item has a doc comment, private ones too. To read them as a website:

```sh
cargo doc --document-private-items --no-deps --open
```

| I want to… | Look at |
| --- | --- |
| change a command or an option | `src/main.rs` |
| change a screen | `src/tui/view.rs` for looks, `src/tui/mod.rs` for keys |
| support another kind of location | `src/storage.rs` |
| read or write another Windows setting | `src/platform.rs` |
| change a message about restic | `Restic::check` in `src/restic.rs` |
| match another Windows app to Linux | `src/modules/linux_apps.tsv` |
| support another desktop | `apply_theme` in `src/platform_linux.rs` |
| change what the demo shows | `src/demo.rs` |
| change the icon of the program | `assets/icon.ico`, embedded by `build.rs` |

## Test

```sh
cargo test                                 # unit, integration and documentation tests
cargo clippy --all-targets -- -D warnings  # lints, including missing documentation
cargo fmt
```

`cargo test` only touches temporary folders.

| Tests | Where | What they cover |
| --- | --- | --- |
| Unit | at the end of each file | Parsing, safe paths, old formats, conflict rules |
| Interface | `src/tui/tests.rs` | Keys, every screen at many sizes, readable colors. They draw to memory, not to a terminal |
| Integration | `tests/engine.rs` | The real engine and the real restic, on made-up files |
| Windows to Linux | `tests/linux.rs` | The real program restores a Windows-style backup. The tools of the desktop are replaced by scripts that write down how they were called |
| Real Linux tools | `scripts/linux-e2e.sh` | The same restore with the real NetworkManager, Flatpak and GNOME settings on Ubuntu |
| Documentation | `tests/docs.rs`, `tests/site.rs` | Every file is on the map, links work, long functions are explained, the website is translated, and its files have a current `?v=` |
| Examples | in doc comments | That the examples are right |
| Real Windows | `scripts/windows-e2e.ps1` | Back up a machine, change it, restore it, compare |
| Real terminal | `scripts/ptyrun.py` | Presses keys in a real Windows terminal and reads the screen |

The scripts change the machine they run on, so they run on CI only.

**Not covered yet:** installing apps with winget, adding Wi-Fi networks on Windows, connecting to a network, KDE Plasma, Cinnamon, and restoring on ARM64. Help is welcome.

## Add a module

A module saves one thing. As an example, let us save the keyboard layouts.

**1. Reach Windows in one place.** Add the functions to `src/platform.rs`, and the Linux version to `src/platform_linux.rs`:

```rust
/// The current user's keyboard layouts, in order of preference.
pub fn keyboard_layouts() -> Vec<String> { /* read the registry */ }
```

**2. Write the module** in `src/modules/keyboard.rs`:

```rust
//! Keyboard layouts.

/// The `keyboard` module.
pub struct Keyboard;

impl Module for Keyboard {
    fn name(&self) -> &'static str {
        "keyboard"
    }

    /// Saves the list of layouts.
    fn backup(&self, _: &Engine, _: &str, dir: &Path) -> Result<Captured> {
        let layouts = platform::keyboard_layouts();
        util::write_json(&dir.join("keyboard.json"), &layouts)?;
        Ok(Captured {
            items: layouts.len(),
            details: count(layouts.len(), "layout"),
            ..Default::default()
        })
    }

    /// Reads the list back. Must not write, and must fail if it is unusable.
    fn preview(&self, _: &Engine, dir: &Path, _: &ModuleStatus) -> Result<ModulePreview> {
        let layouts: Vec<String> = util::read_json(&dir.join("keyboard.json"))?;
        Ok(ModulePreview {
            details: count(layouts.len(), "layout"),
            ..Default::default()
        })
    }

    /// Applies the list.
    fn restore(&self, _: &Engine, dir: &Path, _: &ModuleStatus) -> Result<Restored> {
        /* … */
    }
}
```

**3. Register it** in `src/modules/mod.rs`: declare the file, and add the module to `MODULE_NAMES`, `all()` and `describe()`.

**4. Prove it.** Add a unit test for anything that parses, and extend `scripts/windows-e2e.ps1`: set a value, back up, change the value, restore, compare.

**5. Tell people.** Update the tables in [README.md](../README.md), the [user guide](USER_GUIDE.md#choose-what-is-saved) and the [backup format](BACKUP_FORMAT.md).

Before you start, check that your module follows these rules:

- The name is stored in backups and can never change.
- Something that could not be saved is a warning in `Captured::warnings`. Return an error only when nothing useful was saved.
- Secrets go into a `SecretDir` and from there into the repository, never into `dir`. `src/modules/wifi.rs` shows how.
- Paths from a backup go through `util::safe_join`.
- If Windows does not let programs change something, write a checklist instead of using a trick.

## Match another app

`src/modules/linux_apps.tsv` has one line for each app, with tabs in between:

```text
VideoLAN.VLC	org.videolan.VLC
Microsoft.Office	org.libreoffice.LibreOffice	LibreOffice
```

The columns are the winget id, the Flathub id, and a name **only if it is a different app**. An app with a name in the third column is suggested and never installed. Check that both ids exist.

## Translate

The English text in the code is the key, so nothing has to be named. To add a language:

1. Copy `src/lang/de.tsv`, and translate the second column. Keep every `{}`.
2. Add the language to `LANGUAGES` in `src/lang/mod.rs`.
3. Run `cargo test`. It lists missing and unused texts, and checks that every screen still fits.

The website has its own texts in `site/lang.js`, with the same languages. Give a new element a `data-t` key and add the key to each language. `cargo test` finds what is missing.

In the code, wrap a new text in `t("…")`, in `tf("… {} …", &[&value])` if it contains values, or in `n("…")` inside a constant.

## Conventions

**Code.** Keep it small. Prefer the standard library to a new dependency, and one clear function to a framework. Only `platform.rs` may contain `unsafe`, and each block says in a `SAFETY` comment why it is sound.

**Comments** say what the code cannot: why something is done, what surprised us, what must stay true. CI rejects an item without a doc comment, and a function of more than 40 lines without a comment inside.

**Messages** are for people who just want their PC back. Say what happened and what to do next. Avoid jargon and blame.

**Errors.** Use `anyhow` with `.context("read the font list")`, worded so that it reads well after "Error:". Add a typed error only if a caller acts on it.

**Commits.** One change per commit, with a subject that completes "This commit will…", such as "Skip bitmap fonts".

## Continuous integration

Every push and pull request runs all of this. A push to `main` also publishes.

```mermaid
flowchart LR
    push([Push]) --> test["Format, lint, test<br>Linux and Windows"]
    push --> build["Build for Windows<br>x64 and ARM64"]
    push --> lin["Build for Linux<br>x64 and ARM64"]
    push --> docker[Docker demo]
    build --> e2e["Back up and restore<br>a real Windows"]
    test --> release
    lin --> release
    docker --> release
    e2e --> release{"main, and a<br>new version?"}
    release -->|yes| publish[Publish the release]
    release -->|no| site
    publish --> site[Update the website]
    site --> installer["Run the installers<br>on clean machines"]
```

The terminal picture on the website is drawn by a test from the real interface, so it is never out of date. The installers are also checked every Monday.

## Release

1. Raise `version` in `Cargo.toml` and in the `ditch-windows` entry of `Cargo.lock`.
2. Write `docs/releases/vX.Y.Z.md`. It becomes the text of the release.
3. Push to `main`.

Versions follow [semantic versioning](https://semver.org). Within 1.x, older backups must open, and commands, options, exit codes and settings must keep their meaning.

When every check passes, CI publishes the release with its checksums. If a version is released already, that step does nothing. On `main`, a new push waits for the run before it, so it cannot interrupt a release.

Then add the packages, and commit the two files that this changes:

```sh
packaging/release.sh X.Y.Z
```

If the interface looks different, draw the screenshots again with `media/make.py`.
