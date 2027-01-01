# Every file and its job

A map for finding your way. [Architecture](ARCHITECTURE.md) explains how the parts work together. A test fails when a file is missing here, so this list is complete.

New here? Read the files marked with ⭐ in this order.

## The program

| File | Job |
| --- | --- |
| `src/main.rs` | The command line: every command and option, and what they print |
| `src/lib.rs` | Lists the parts of the program |
| ⭐ 1. `src/engine.rs` | The heart. Runs modules, and makes, lists, opens, restores and verifies backups |
| ⭐ 2. `src/modules/mod.rs` | What a module is, and the list of all of them |
| ⭐ 3. `src/modules/theme.rs` | Wallpaper, accent color, dark or light mode. The simplest real module |
| `src/modules/files.rs` | Your folders |
| `src/modules/fonts.rs` | Fonts you added |
| `src/modules/wifi.rs` | Networks and passwords, for Windows and for NetworkManager |
| `src/modules/apps.rs` | Installed programs, through winget |
| `src/modules/flatpak.rs` | The same programs on Linux, from Flathub |
| `src/modules/linux_apps.tsv` | Which Windows app is which Linux app. Easy to extend |
| `src/modules/default_apps.rs` | Which app opened what |
| ⭐ 4. `src/restore_files.rs` | Puts files in place without losing existing ones |
| `src/restic.rs` | Finds, downloads and runs restic, and explains its errors |
| `src/manifest.rs` | The record stored with each backup |
| `src/platform.rs` | Everything that talks to Windows |
| `src/platform_linux.rs` | The same functions for Linux |
| `src/proc.rs` | Runs other programs, and can stop them |
| `src/config.rs` | The settings file |
| `src/storage.rs` | Turns what people type into a backup location |
| `src/paths.rs` | Where things are stored, and finding a plugged-in backup |
| `src/util.rs` | Hashing, safe paths, writing files, formatting |
| `src/demo.rs` | Made-up data for the demo and the tests |

## The full-screen interface

| File | Job |
| --- | --- |
| ⭐ 5. `src/tui/mod.rs` | What is on the screen, and what each key does |
| `src/tui/view.rs` | Draws it. Colors are at the top |
| `src/tui/worker.rs` | Does the slow work on a second thread |
| `src/tui/tests.rs` | Tests, and the pictures for the website |
| `src/lang/mod.rs` | Finds the translation of a text |
| `src/lang/de.tsv`, `src/lang/es.tsv`, `src/lang/fr.tsv` | German, Spanish and French |

## Tests and helpers

| File | Job |
| --- | --- |
| `tests/engine.rs` | Backups and restores with the real restic |
| `tests/linux.rs` | A Windows backup restored on Linux, the demo, and the packages |
| `tests/windows.rs` | The demo on Windows |
| `tests/site.rs` | The website is translated completely, and browsers do not mix old and new files |
| `tests/docs.rs` | The documentation matches the project |
| `scripts/windows-e2e.ps1` | Backs up and restores a real Windows. CI only |
| `scripts/linux-e2e.sh` | Restores with real desktop tools. CI only |
| `scripts/ptyrun.py` | Presses keys in a real Windows terminal. CI only |
| `build.rs`, `assets/icon.ico` | The icon and version of the `.exe` |
| `Dockerfile` | A disposable place to try the demo |

## Website and pictures

| File | Job |
| --- | --- |
| `site/index.html` | The page, in English |
| `site/style.css` | Its looks |
| `site/site.js` | Boxes, Copy buttons, the language menu, and when the cart rolls in |
| `site/lang.js` | The page in other languages |
| `site/install.ps1`, `site/install.sh` | What the install commands run |
| `site/demo.ps1`, `site/demo.sh` | What the demo commands run |
| `site/logo.svg`, `site/hero.svg`, `site/icon.svg` | The logo: plain, animated, and for small sizes. Drawn by `site-src/logo.py` |
| `site-src/logo.py` | Draws the logo |
| `site-src/icon.py` | Turns it into `assets/icon.ico` |
| `site-src/og.html` | The picture shown when the page is shared |
| `media/make.py` | Draws the posters and screenshots |

## Packages and automation

| File | Job |
| --- | --- |
| `packaging/release.sh` | Adds the packages to a release and updates the two files below |
| `packaging/deb.py` | Builds the package for Debian and Ubuntu |
| `packaging/ditch-windows.desktop` | The entry in the menu of a Linux desktop |
| `packaging/arch/PKGBUILD` | The package for Arch |
| `packaging/scoop/ditch-windows.json` | The package for Scoop |
| `.github/workflows/ci.yml` | Tests, builds, releases and publishes the website |
| `.github/workflows/install.yml` | Tries the install commands on clean machines |
| `AGENTS.md` | Rules and routines for coding agents |
