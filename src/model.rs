//! Data structures persisted in `config.json` and snapshot JSON files.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Current on-disk repository and snapshot format version.
pub const FORMAT_VERSION: u32 = 1;

/// Repository configuration stored at the repository root.
#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    /// Version used to reject incompatible repository layouts.
    pub format_version: u32,
}

/// An immutable description of one backed-up directory state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    /// Snapshot schema version.
    pub format_version: u32,
    /// Timestamp-based identifier used as the snapshot filename.
    pub id: String,
    /// UTC time at which the snapshot was completed.
    pub created_at: DateTime<Utc>,
    /// Canonical source directory recorded for display purposes.
    pub source: String,
    /// Directories and files required to reconstruct the snapshot.
    pub entries: Vec<SnapshotEntry>,
}

impl Snapshot {
    /// Count regular files represented by this snapshot.
    pub fn file_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| matches!(entry, SnapshotEntry::File { .. }))
            .count()
    }
}

/// A directory or regular file recorded relative to the snapshot root.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SnapshotEntry {
    /// A directory, including an empty directory.
    Directory {
        /// Safe relative path beneath the source root.
        path: String,
    },
    /// A regular file backed by a content-addressed object.
    File {
        /// Safe relative path beneath the source root.
        path: String,
        /// File length captured during backup.
        size: u64,
        /// Modification time when it can be represented as Unix seconds.
        modified_unix_seconds: Option<i64>,
        /// Lowercase SHA-256 digest naming the stored object.
        hash: String,
    },
}
