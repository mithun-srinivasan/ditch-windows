# Contributing

Bug reports, ideas, documentation and code are all welcome. You do not need to know Rust or own a Windows PC to help.

## Report a bug

[Open an issue](https://github.com/mithun-srinivasan/ditch-windows/issues) with:

- what you did, what you expected, and what happened instead
- the output of `ditch-windows --version`
- your version of Windows, or your distribution and desktop
- the relevant lines from `%APPDATA%\ditch-windows\logs` or `~/.config/ditch-windows/logs`

Logs can contain names of files and networks. Remove what you do not want to share.

Found a security problem? Please [report it privately](SECURITY.md).

## Suggest something

Say what you are trying to do, not only what you would like to have. There may be a way already, or a better one. The [roadmap](docs/ROADMAP.md) lists what is planned and what is not.

## Change something

1. Pick an [idea](docs/ROADMAP.md#good-first-contributions) or an open issue. For anything larger than a small fix, open an issue first, so that nobody works in vain.
2. Follow the [development guide](docs/DEVELOPMENT.md) to build the program and try the demo.
3. Make your change, with a test that fails without it.
4. Run the same checks as CI:

   ```sh
   cargo fmt
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```

5. Open a pull request. Say what changed and why, and how you tested it.

A pull request is ready to merge when CI passes, the documentation still matches, and someone else could understand the change without asking you.

> [!WARNING]
> Do not test on data you care about. `ditch-windows demo` and `cargo test` only use made-up files.

Using a coding agent is fine. Point it at [AGENTS.md](AGENTS.md), and only send what you understand and can explain yourself.

## Be kind

Assume good intentions, explain your reasons, and criticize code rather than people. Questions are welcome, including the ones that seem too simple.
