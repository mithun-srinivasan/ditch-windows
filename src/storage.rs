//! Turns what a person types as a backup location into a restic repository.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::paths;

/// Accepts a folder, a drive (`E:` or `usb:E:`), `s3:`, `rclone:` and the
/// other network backends restic understands.
///
/// ```
/// use ditch_windows::storage::parse;
///
/// if cfg!(windows) {
///     assert_eq!(parse("E:").unwrap(), r"E:\ditch-windows-repo");
/// }
/// assert_eq!(parse("s3://bucket/pc").unwrap(), "s3:s3.amazonaws.com/bucket/pc");
/// ```
pub fn parse(spec: &str) -> Result<String> {
    let spec = spec.trim().trim_matches('"').trim();
    if spec.is_empty() {
        bail!("enter a folder, a drive such as E:, or a restic URL");
    }
    let lower = spec.to_ascii_lowercase();
    if lower.starts_with("local:") {
        return folder(&spec[6..]);
    }
    if lower.starts_with("usb:") {
        let rest = spec[4..].trim();
        if !starts_with_drive(rest) {
            bail!("a USB location needs a drive letter, for example usb:E:");
        }
        return folder(rest);
    }
    if lower.starts_with("s3:") {
        return s3(&spec[3..]);
    }
    if lower.starts_with("rclone:") {
        if !spec[7..].contains(':') {
            bail!("an rclone location looks like rclone:remote:path");
        }
        return Ok(spec.to_string());
    }
    if ["sftp:", "rest:", "b2:", "azure:", "gs:", "swift:"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return Ok(spec.to_string());
    }
    folder(spec)
}

/// Whether a path in a backup comes from Windows.
pub fn is_windows_path(path: &str) -> bool {
    starts_with_drive(path) || path.starts_with(r"\\")
}

/// True for `E:` and anything after it.
fn starts_with_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// Turns a folder or drive into a full path.
fn folder(path: &str) -> Result<String> {
    let path = path.trim();
    if path.is_empty() {
        bail!("the backup folder is empty");
    }
    // On Linux, `E:` would become a folder with that name in the current one.
    if !cfg!(windows) && starts_with_drive(path) {
        bail!(
            "Linux has no drive letters; open the drive in your file manager, then type its folder, such as /media/me/USB"
        );
    }
    // A bare drive means "a folder on that drive", never the drive root.
    if starts_with_drive(path) && path[2..].trim_matches(['\\', '/']).is_empty() {
        return Ok(format!("{}\\ditch-windows-repo", path[..2].to_uppercase()));
    }
    if starts_with_drive(path) && !path[2..].starts_with(['\\', '/']) {
        bail!("write the full path after the drive letter, for example D:\\Backups");
    }
    let expanded = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['\\', '/']) => {
            paths::home_dir()?.join(rest.trim_start_matches(['\\', '/']))
        }
        _ => PathBuf::from(path),
    };
    if starts_with_drive(path) || expanded.is_absolute() {
        // Pointing at the drive is enough to find the backups on it.
        let inside = expanded.join(paths::REPO_NAME);
        let folder = if !paths::is_repo(&expanded) && paths::is_repo(&inside) {
            inside
        } else {
            expanded
        };
        return Ok(folder.to_string_lossy().into_owned());
    }
    // Relative paths would silently change meaning with the current folder.
    Ok(std::env::current_dir()?
        .join(expanded)
        .to_string_lossy()
        .into_owned())
}

/// Accepts both `s3://bucket/prefix`, as the AWS tools write it, and restic's
/// `s3:host/bucket`.
fn s3(rest: &str) -> Result<String> {
    if let Some(bucket) = rest.strip_prefix("//") {
        let bucket = bucket.trim_matches('/');
        if bucket.is_empty() {
            bail!("the S3 location needs a bucket name");
        }
        return Ok(format!("s3:s3.amazonaws.com/{bucket}"));
    }
    // A custom server may be given with `https://` in front.
    let after_scheme = rest.split_once("://").map_or(rest, |(_, r)| r);
    match after_scheme.split_once('/') {
        Some((host, bucket)) if !host.is_empty() && !bucket.trim_matches('/').is_empty() => {
            Ok(format!("s3:{rest}"))
        }
        _ => bail!("an S3 location looks like s3:s3.amazonaws.com/bucket/folder"),
    }
}

/// The folder of a repository that lives on a local disk.
pub fn local_path(repo: &str) -> Option<&Path> {
    // A single letter before the colon is a drive. More than that is a scheme
    // such as `s3` or `rclone`.
    let remote = !starts_with_drive(repo)
        && repo
            .split_once(':')
            .is_some_and(|(scheme, _)| scheme.chars().all(|c| c.is_ascii_alphanumeric()));
    (!remote).then(|| Path::new(repo))
}

/// Hides credentials embedded in a repository URL.
///
/// ```
/// use ditch_windows::storage::redact;
///
/// let shown = redact("rest:https://me:secret@host/pc");
/// assert_eq!(shown, "rest:https://me:***@host/pc");
/// ```
pub fn redact(repo: &str) -> String {
    if let Some((scheme, rest)) = repo.split_once("://") {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        if let Some((user, host)) = host.rsplit_once('@') {
            let user = user.split(':').next().unwrap_or_default();
            return format!("{scheme}://{user}:***@{host}/{path}");
        }
    }
    repo.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_drives() {
        for (input, want) in [
            ("E:", "E:\\ditch-windows-repo"),
            ("e:\\", "E:\\ditch-windows-repo"),
            ("usb:e:", "E:\\ditch-windows-repo"),
            ("usb:E:\\backups", "E:\\backups"),
            ("\"D:\\My Backups\"", "D:\\My Backups"),
            ("local:D:\\x", "D:\\x"),
        ] {
            if cfg!(windows) {
                assert_eq!(parse(input).unwrap(), want, "{input}");
            } else {
                assert!(parse(input).is_err(), "{input} means nothing on Linux");
            }
        }
    }

    #[test]
    fn parses_locations() {
        for (input, want) in [
            ("s3://bucket/prefix", "s3:s3.amazonaws.com/bucket/prefix"),
            (
                "s3:https://minio.test:9000/b/p",
                "s3:https://minio.test:9000/b/p",
            ),
            ("rclone:gdrive:ditch", "rclone:gdrive:ditch"),
            ("sftp:me@host:/srv", "sftp:me@host:/srv"),
        ] {
            assert_eq!(parse(input).unwrap(), want, "{input}");
        }
    }

    #[test]
    fn finds_the_backups_inside_a_drive() {
        let dir = tempfile::tempdir().unwrap();
        let drive = dir.path().to_string_lossy().into_owned();
        assert_eq!(parse(&drive).unwrap(), drive);
        let repo = dir.path().join(paths::REPO_NAME);
        std::fs::create_dir_all(repo.join("snapshots")).unwrap();
        std::fs::write(repo.join("config"), "x").unwrap();
        assert_eq!(parse(&drive).unwrap(), repo.to_string_lossy());
        assert_eq!(
            parse(&repo.to_string_lossy()).unwrap(),
            repo.to_string_lossy()
        );
    }

    #[test]
    fn rejects_incomplete_locations() {
        for bad in [
            "",
            "  ",
            "usb:",
            "usb:backups",
            "s3:",
            "s3://",
            "s3:host",
            "rclone:x",
            "D:x",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn knows_local_from_remote() {
        assert!(local_path("D:\\x").is_some());
        assert!(local_path("/srv/x").is_some());
        assert!(local_path("s3:host/b").is_none());
        assert!(local_path("rclone:a:b").is_none());
    }

    #[test]
    fn redacts_credentials() {
        assert_eq!(
            redact("rest:https://me:secret@host:8000/r"),
            "rest:https://me:***@host:8000/r"
        );
        assert_eq!(redact("D:\\x"), "D:\\x");
    }
}
