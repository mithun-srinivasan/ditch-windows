# Where things are stored

Only two things matter for getting your PC back: **the repository** and **your passphrase**.

| What | Where | Encrypted | Needed to restore |
| --- | --- | --- | --- |
| Repository | The location you chose | Yes | **Yes** |
| Passphrase | Nowhere. You keep it | | **Yes** |
| Config | `%APPDATA%\ditch-windows\config.yaml` | No | No |
| Record of each backup | `%APPDATA%\ditch-windows\backups\` | No | No |
| Logs | `%APPDATA%\ditch-windows\logs\` | No | No |
| Checklists and wallpaper from a restore | `%APPDATA%\ditch-windows\restored\` | No | No |
| restic, if ditch-windows downloaded it | `%APPDATA%\ditch-windows\bin\` | No | No |
| Temporary files | `%APPDATA%\ditch-windows\tmp\`, removed after each run. Only you can open it | No | No |

On Linux, read `~/.config/ditch-windows` for `%APPDATA%\ditch-windows`. Set `DITCH_WINDOWS_HOME` to use a different folder. Backup records contain app and folder counts, your PC name and your user name. Logs can contain file names and Wi-Fi network names, never passwords.

Keep the `restored` folder while you use a restored wallpaper: your desktop loads it from there.

## Opening a backup without ditch-windows

The repository is a normal [restic](https://restic.net) repository, so you are never locked in:

```powershell
restic -r E:\ditch-windows-repo snapshots
restic -r E:\ditch-windows-repo restore SNAPSHOT_ID --target C:\recovered
```

On Linux, use the path of the drive, such as `/run/media/me/USB/ditch-windows-repo`.

Files are in the snapshots tagged `kind=files`.

## Free space

Restoring files needs free space on the drive with your home folder for the largest folder you restore, because files are unpacked and checked before they are moved into place.

## Removing old backups

ditch-windows never deletes backups. To remove old ones, use restic. Each backup is made of several snapshots that share a `backup=...` tag, so remove all of them together:

```powershell
restic -r E:\ditch-windows-repo forget --tag backup=20261230T181500Z-a1b2c3 --unsafe-allow-remove-all --prune
```
