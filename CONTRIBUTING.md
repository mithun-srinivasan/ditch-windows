# Contributing

Bug reports, ideas and code are all welcome. For a larger change, open an issue first so we can agree on the approach.

## Build and test

You need [Rust](https://rustup.rs) and restic (`cargo run -- setup` downloads it on Windows).

```powershell
cargo run -- demo --interactive
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt
```

`cargo test` works in temporary folders with made-up data. `scripts/windows-e2e.ps1` changes the theme, fonts and files of the machine it runs on, so it only runs on CI.

## Reporting a bug

Include the output of `ditch-windows --version`, your Windows version, and the relevant lines from `%APPDATA%\ditch-windows\logs`. Remove file and network names you do not want to share.

## Releasing

Raise `version` in `Cargo.toml` and `Cargo.lock`, add `docs/releases/vX.Y.Z.md`, and push to `main`. When every check passes, CI publishes the release, updates the website and tests the installer.
