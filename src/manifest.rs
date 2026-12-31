//! The record written with every backup. Schema 1 is shared with v0.1.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::util::{self, null_default};

/// The newest manifest layout this version can read. Raise it only when an
/// older version would misunderstand the result.
pub const SCHEMA_VERSION: u32 = 1;

/// Describes one backup: where it came from, what each module did, and the
/// hashes that prove its metadata is intact.
///
/// Fields that v0.1 did not write have defaults, so its backups still open.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    /// Compared with [`SCHEMA_VERSION`] before anything else is trusted.
    pub schema_version: u32,
    /// See [`crate::paths::new_backup_id`].
    pub backup_id: String,
    /// Version of ditch-windows that made the backup.
    #[serde(default)]
    pub tool_version: String,
    /// Operating system, as Rust names it: `windows` or `linux`.
    #[serde(default)]
    pub os: String,
    /// Processor architecture, such as `x86_64`.
    #[serde(default)]
    pub arch: String,
    /// Name of the PC, shown when choosing a backup.
    #[serde(default)]
    pub hostname: String,
    /// Account that made the backup.
    #[serde(default)]
    pub username: String,
    /// Windows build number, or 0 when unknown.
    #[serde(default)]
    pub windows_build: u32,
    /// When the backup began. This is the time shown to people.
    pub started_utc: DateTime<Utc>,
    /// When the last module finished.
    pub completed_utc: DateTime<Utc>,
    /// Total time in milliseconds.
    #[serde(default)]
    pub duration_ms: u64,
    /// The repository location with any password removed.
    #[serde(default)]
    pub repo_info: String,
    /// One entry for each module that ran, by name.
    #[serde(default, deserialize_with = "null_default")]
    pub modules: BTreeMap<String, ModuleStatus>,
    /// SHA-256 of every metadata file, by path inside the snapshot.
    #[serde(default, deserialize_with = "null_default")]
    pub hashes: BTreeMap<String, String>,
    /// Every restic snapshot that belongs to this backup.
    #[serde(default, deserialize_with = "null_default")]
    pub snapshot_ids: Vec<String>,
    /// True when something you asked for was not fully captured.
    #[serde(default)]
    pub partial: bool,
}

/// How one module did during a backup.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModuleStatus {
    /// Name of the module, the same as its key in the manifest.
    pub name: String,
    /// False when the module failed. Nothing of it can be restored then.
    pub success: bool,
    /// Set by v0.1 only.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
    /// Why the module failed. Empty on success.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
    /// Things that were asked for but not fully saved.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// How many files, networks, fonts or apps were saved.
    pub item_count: usize,
    /// One line for people, such as `12 fonts`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub details: String,
    /// Time this module took, in milliseconds.
    pub duration_ms: u64,
    /// Extra snapshots the module made for large or secret data.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_default"
    )]
    pub snapshots: Vec<String>,
    /// One digest over all of the module's metadata files.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hash: String,
}

impl Manifest {
    /// Loads a manifest, refusing one from a newer, incompatible version.
    pub fn read(path: &Path) -> Result<Self> {
        let m: Self = util::read_json(path)?;
        if m.schema_version > SCHEMA_VERSION {
            bail!("this backup was made by a newer ditch-windows; update and try again");
        }
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_v01_manifest_with_nulls() {
        let json = r#"{"schema_version":1,"backup_id":"x","tool_version":"0.1","go_version":"go1.23",
            "os":"windows","arch":"amd64","hostname":"PC","username":"me",
            "started_utc":"2025-01-02T03:04:05.123456789Z","completed_utc":"2025-01-02T03:04:06Z",
            "duration_ms":1000,"repo_info":"D:\\r","hashes":null,"partial":false,
            "modules":{"files":{"name":"files","success":true,"needs_admin":true,"item_count":2,"duration_ms":3,"snapshots":["abc"]}}}"#;
        let m: Manifest = serde_json::from_str(json).unwrap();
        assert_eq!(m.modules["files"].snapshots, ["abc"]);
        assert!(m.hashes.is_empty());
    }

    #[test]
    fn refuses_newer_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("manifest.json");
        std::fs::write(&path, r#"{"schema_version":2,"backup_id":"x","started_utc":"2025-01-02T03:04:05Z","completed_utc":"2025-01-02T03:04:05Z"}"#).unwrap();
        assert!(
            Manifest::read(&path)
                .unwrap_err()
                .to_string()
                .contains("newer")
        );
    }
}
