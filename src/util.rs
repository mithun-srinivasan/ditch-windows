//! Small filesystem, hashing and formatting helpers.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

/// Accepts JSON `null` where a default value is expected. Backups written by
/// v0.1 store empty lists as `null`.
pub fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Bytes as lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The reverse of [`hex`]. `None` when the text is not valid.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// SHA-256 of a block of memory, as hexadecimal.
pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// SHA-256 of a file, read in pieces so its size does not matter.
pub fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Hashes every regular file below `root`. Keys use forward slashes.
pub fn hash_dir(root: &Path) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for entry in WalkDir::new(root) {
        let entry = entry?;
        if entry.file_type().is_file() {
            let rel = slash(entry.path().strip_prefix(root)?);
            out.insert(rel, hash_file(entry.path())?);
        }
    }
    Ok(out)
}

/// A stable digest over a set of file hashes.
pub fn digest_hashes(hashes: &BTreeMap<String, String>) -> String {
    let mut hasher = Sha256::new();
    for (k, v) in hashes {
        hasher.update(format!("{k}={v}\n"));
    }
    hex(&hasher.finalize())
}

/// Checks every expected file below `root`; returns one line per problem.
pub fn verify_hashes(root: &Path, expected: &BTreeMap<String, String>) -> Vec<String> {
    expected
        .iter()
        .filter_map(|(rel, want)| {
            let path = match safe_join(root, rel) {
                Ok(p) => p,
                Err(e) => return Some(e.to_string()),
            };
            match hash_file(&path) {
                Ok(got) if got.eq_ignore_ascii_case(want) => None,
                Ok(_) => Some(format!("{rel}: contents changed since the backup")),
                Err(e) => Some(format!("{rel}: {e}")),
            }
        })
        .collect()
}

/// A path with forward slashes, so manifests look the same everywhere.
pub fn slash(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Joins a relative path from backup metadata, refusing anything that would
/// leave `root`.
///
/// ```
/// use std::path::Path;
/// use ditch_windows::util::safe_join;
///
/// assert!(safe_join(Path::new("stage"), "modules/fonts.json").is_ok());
/// assert!(safe_join(Path::new("stage"), "../outside").is_err());
/// ```
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel_path = Path::new(rel);
    // A colon would allow `C:x`, which ignores the root, and `file:stream`,
    // which writes a hidden NTFS stream.
    let ok = !rel.is_empty()
        && !rel.contains(':')
        && rel_path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !ok {
        bail!("backup contains an unsafe path: {rel}");
    }
    Ok(root.join(rel_path))
}

/// Writes via a temporary sibling so readers never see a half-written file.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path.parent().context("path has no parent folder")?;
    fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("write in {}", parent.display()))?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)
        .with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

/// Writes readable JSON, atomically.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let mut data = serde_json::to_vec_pretty(value)?;
    data.push(b'\n');
    write_atomic(path, &data)
}

/// Reads JSON. Errors name the file but not its folder, which is usually a
/// temporary one that would mean nothing to the reader.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let data = fs::read(path).with_context(|| format!("read {name}"))?;
    // v0.1 wrote some files with a byte order mark.
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
    serde_json::from_slice(data).with_context(|| format!("parse {name}"))
}

/// A size for people, such as `1.5 GiB`.
///
/// ```
/// use ditch_windows::util::human_bytes;
///
/// assert_eq!(human_bytes(1536), "1.5 KiB");
/// ```
pub fn human_bytes(n: u64) -> String {
    /// Each unit is 1024 times the one before it.
    const UNITS: [&str; 5] = ["KiB", "MiB", "GiB", "TiB", "PiB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut value = n as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// `1 file`, `2 files`.
pub fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// Shortens text to `max` characters.
pub fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_blocks_escapes() {
        let root = Path::new("root");
        assert!(safe_join(root, "files/user/a.ttf").is_ok());
        for bad in [
            "../x",
            "a/../../x",
            "/etc/passwd",
            "C:/x",
            "C:x",
            "",
            "a:stream",
        ] {
            assert!(safe_join(root, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(unhex(&hex(&[0, 171, 255])), Some(vec![0, 171, 255]));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }

    #[test]
    fn detects_changed_and_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a"), "one").unwrap();
        fs::write(dir.path().join("b"), "two").unwrap();
        let hashes = hash_dir(dir.path()).unwrap();
        assert!(verify_hashes(dir.path(), &hashes).is_empty());
        fs::write(dir.path().join("a"), "changed").unwrap();
        fs::remove_file(dir.path().join("b")).unwrap();
        assert_eq!(verify_hashes(dir.path(), &hashes).len(), 2);
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(human_bytes(1023), "1023 B");
        assert_eq!(human_bytes(1536), "1.5 KiB");
        assert_eq!(human_bytes(u64::MAX), "16384.0 PiB");
    }
}
