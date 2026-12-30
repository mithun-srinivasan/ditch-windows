//! The record written with every backup. Schema 1 is shared with v0.1.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::util::{self, null_default};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    pub backup_id: String,
    #[serde(default)]
    pub tool_version: String,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub arch: String,
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub windows_build: u32,
    pub started_utc: DateTime<Utc>,
    pub completed_utc: DateTime<Utc>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub repo_info: String,
    #[serde(default, deserialize_with = "null_default")]
    pub modules: BTreeMap<String, ModuleStatus>,
    #[serde(default, deserialize_with = "null_default")]
    pub hashes: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "null_default")]
    pub snapshot_ids: Vec<String>,
    /// True when something you asked for was not fully captured.
    #[serde(default)]
    pub partial: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModuleStatus {
    pub name: String,
    pub success: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub item_count: usize,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub details: String,
    pub duration_ms: u64,
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_default"
    )]
    pub snapshots: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hash: String,
}

impl Manifest {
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
