# Backup format

What ditch-windows writes into a restic repository. This is schema version 1, which every version so far uses.

You can read all of it with restic alone. See [opening a backup without ditch-windows](STORAGE.md#opening-a-backup-without-ditch-windows).

## Snapshots and tags

A backup consists of up to three snapshots with the same `backup` tag.

| Tag | On | Meaning |
| --- | --- | --- |
| `backup=<id>` | all | Which backup it belongs to |
| `kind=metadata` | the metadata snapshot | Contains `manifest.json`. Written last |
| `kind=files` | the files snapshot | Your folders |
| `kind=wifi` | the Wi-Fi snapshot | One XML file for each network |
| `module=files`, `module=wifi` | their snapshots | Which module made it |
| `tool=ditch-windows` | all | Keeps other backups in the same repository apart |

An id is the UTC start time and six random hexadecimal digits: `20261230T181500Z-a1b2c3`. Ids sort by age.

## The metadata snapshot

```text
manifest.json
modules/
  winget/
    apps.json                 exactly what winget export wrote
    inventory.json            all apps, grouped by how to reinstall them
    manual-reinstall.md       checklist for apps winget does not know
  default-apps/
    defaultapps.json
  fonts/
    fonts.json
    files/0000-Inter.ttf      numbered, so equal names cannot collide
  theme/
    theme.json
    assets/wallpaper.jpg
  wifi/
    wifi.json                 names only
  files/
    files.json                which folders, and where they were
```

A module that was not selected has no folder.

## manifest.json

```json
{
  "schema_version": 1,
  "backup_id": "20261230T181500Z-a1b2c3",
  "tool_version": "1.0.1",
  "os": "windows",
  "arch": "x86_64",
  "hostname": "OLD-LAPTOP",
  "username": "me",
  "windows_build": 26300,
  "started_utc": "2026-12-30T18:15:00Z",
  "completed_utc": "2026-12-30T18:16:00Z",
  "duration_ms": 60000,
  "repo_info": "E:\\ditch-windows-repo",
  "modules": {
    "fonts": {
      "name": "fonts",
      "success": true,
      "item_count": 1,
      "details": "1 font",
      "duration_ms": 120,
      "hash": "…"
    }
  },
  "hashes": {
    "modules/fonts/fonts.json": "…",
    "modules/fonts/files/0000-Inter.ttf": "…"
  },
  "snapshot_ids": ["…"],
  "partial": false
}
```

| Field | Notes |
| --- | --- |
| `schema_version` | A program refuses a number higher than it knows |
| `repo_info` | Without any password |
| `modules.*.success` | `false` means nothing of this module can be restored |
| `modules.*.error` | Only on failure |
| `modules.*.warnings` | Only when something was left out |
| `modules.*.snapshots` | Snapshots that hold the module's own data |
| `modules.*.hash` | One SHA-256 over all of the module's hashes |
| `hashes` | SHA-256 by path. Checked before anything is previewed or restored |
| `partial` | `true` when any module failed or had warnings |

`snapshot_ids` lists the snapshots of the modules. The metadata snapshot cannot contain its own id.

## Module files

**`files.json`**: `source_home`, and three lists. `roots` has the folder names as configured, `sources` has where each one really was, in the same order, and `excludes` has the patterns that were left out. `vss` says whether a shadow copy was used. v0.1 has no `sources`; there every folder is `source_home/root`.

**`fonts.json`**: `fonts`, each with `display_name` (the registry name), `file_name`, `backup_file` (the path inside the backup) and `scope` (`user` or `system`).

**`theme.json`**: `theme` holds the registry values, and `wallpaper_file` the path of the picture. A value that did not exist is left out, not stored as 0. Colors are 32-bit numbers in Windows' own order, 0xAABBGGRR for the accent color.

**`wifi.json`**: `profiles` (names) and `count`.

**`defaultapps.json`**: `associations`, each with `kind`, `program` and `prog_id`. v0.1 saved an XML file from DISM instead, `DefaultAppAssociations.xml`, which can still be read.

**`inventory.json`**: the lists `winget`, `store`, `scoop`, `choco` and `manual`. Each app has a `name` and an `install_source`, and a `version`, `publisher` and `package_id` when known.

Every file also has `captured_at`.

## Changing the format

- **Adding** a field is fine: give it a default, so that older backups still open.
- **Removing** a field or changing its meaning needs a higher `SCHEMA_VERSION` in `src/manifest.rs`.
- v0.1 wrote empty lists as `null`. Fields that can contain them use `util::null_default`.
- Keep the tests called `reads_v01_…` passing. They are the promise that old backups open.
