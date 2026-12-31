# Design decisions

The choices that shaped ditch-windows, what else was possible, and what each one costs. If you want to change one of them, open an issue first.

## Translate while restoring, not while saving

**Why.** On Windows, nobody knows yet which Linux it will be. A backup therefore keeps what Windows said, and each restore translates it. When the list of apps grows, old backups benefit too, and the same backup still restores Windows.

**It costs** a list of matching apps that somebody has to maintain.

## Install the same app or nothing

**Why.** Getting LibreOffice when you had Microsoft Office may be a good idea, but it is your decision. Apps that differ are suggested in a checklist.

**It costs** a few minutes with that checklist.

## Use Flatpak for apps on Linux

**Why.** Every distribution has its own package names, but Flathub has one name for all of them, and installing for one user needs no administrator.

**It costs** more disk space, and a setup step where Flatpak is missing.

## Let the English text be the key for translations

**Why.** The code stays readable, a missing translation shows English instead of nothing, and a test can find every text by itself.

**It costs** touching all languages when an English text changes.

## Let restic store and encrypt

**Why.** Backup formats and encryption are easy to get subtly wrong, and mistakes only show when the data is needed. restic is mature, widely used, and works with many kinds of storage. You can also open your backups [without ditch-windows](STORAGE.md#opening-a-backup-without-ditch-windows).

**Instead of** an own archive format, or a zip file with a password.

**It costs** a second program to download, and we depend on its exit codes and JSON output. So a minimum version is enforced, and the downloaded version is pinned with its checksum.

## Run restic as a program, not as a library

**Why.** restic is written in Go and offers no stable library. Its command line is documented and made for scripts.

**It costs** starting a process for each step, and passing the passphrase through the environment.

## Let winget install apps

**Why.** Copying installed programs does not work: they are spread over folders, registry and services. winget installs them properly, and in their latest version.

**It costs** the apps winget does not know. They become a checklist, because an honest list is better than a broken copy.

## Write the metadata snapshot last

**Why.** A backup is listed only if its metadata snapshot exists. A crash at any earlier point leaves nothing that looks like a backup.

**It costs** leftovers after a crash: a files or Wi-Fi snapshot that belongs to no backup. It is not listed, takes up space, and has to be removed with restic.

## Give files and Wi-Fi their own snapshots

**Why.** Files can be larger than the free space on the PC, so they must go straight from their folder into the repository. Wi-Fi passwords should exist unencrypted for as short a time as possible.

**It costs** several snapshots per backup, tied together by a tag. Removing a backup means removing all of them.

## Unpack first, then move into place

**Why.** restic could restore straight over your files. But then a differing file would be gone, and files would arrive with permissions of an account that no longer exists. Unpacking into a private folder lets us compare, keep a `.bak`, and reset permissions.

**It costs** free space for the largest folder while it is restored.

## Preview before every restore

**Why.** A restore changes many things at once, and you should see them first. The same code tells `verify` whether a backup is usable, so a check of the backup and a preview can never disagree.

**It costs** modules a rule they must follow: `preview` never writes, and fails on data it could not restore.

## Do not fake default apps

**Why.** Windows protects these choices with a secret hash. Some tools compute it anyway. That can break with any update, and it works around a decision meant to protect you.

**It costs** you a few minutes with a checklist.

## Know what Windows ships with by counting links

**Why.** Only fonts that you added should be saved. A list of Windows' own fonts would differ between versions and languages. Files that belong to Windows are hard-linked into its component store, and fonts installed later are not.

**It costs** relying on how Windows is serviced. If that changes, too many fonts are saved, which wastes space but loses nothing.

## One `.exe`, in Rust

**Why.** The program has to run on a Windows that was installed a minute ago, where no runtime can be expected. v0.1 was written in Go, with a separate program for its interface. The rewrite made it a single file, and the C runtime is linked in. The Linux version is linked statically with musl, so the same file runs on every distribution.

**It costs** longer builds, and Rust is harder to learn than some alternatives.

## Text interface, two threads, plain channels

**Why.** One small program works in any terminal and over SSH. The engine is ordinary blocking code, which is easy to follow and to test, so it gets a thread of its own instead of an async runtime.

**It costs** one flag, shared by the whole program, for stopping. That is enough as long as one job runs at a time.

## One program for both systems

**Why.** The side that saves and the side that restores share the format, the checks and the interface, so they cannot drift apart. `platform.rs` and `platform_linux.rs` hold what differs, with the same functions in both.

**It costs** keeping two lists of functions in step. The compiler notices when they differ.
