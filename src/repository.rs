//! Content-addressed repository operations.
//!
//! Objects are written through temporary files and snapshots are immutable JSON manifests.
//! Restore validates every referenced object before creating the destination tree.

use crate::model::{Config, FORMAT_VERSION, Snapshot, SnapshotEntry};
use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;
use tempfile::NamedTempFile;
use walkdir::WalkDir;

/// A validated RustVault repository rooted at a filesystem path.
#[derive(Debug)]
pub struct Repository {
    root: PathBuf,
}

/// Measurements produced after a successful backup.
#[derive(Debug, Default)]
pub struct BackupStats {
    /// Identifier assigned to the new snapshot.
    pub snapshot_id: String,
    /// Number of regular files scanned.
    pub scanned_files: usize,
    /// Number of new content objects stored.
    pub new_objects: usize,
    /// Number of files whose objects already existed.
    pub reused_objects: usize,
    /// Number of symbolic links intentionally ignored.
    pub skipped_symlinks: usize,
    /// Total byte length represented by all source files.
    pub logical_bytes: u64,
    /// Bytes newly added to the object store.
    pub new_bytes: u64,
}

/// Result of checking snapshot references and every physical object.
#[derive(Debug, Default)]
pub struct VerificationReport {
    /// Number of physical object files hashed.
    pub checked_objects: usize,
    /// Number of unique objects referenced by snapshots.
    pub referenced_objects: usize,
    /// Human-readable integrity problems; empty means the repository is healthy.
    pub problems: Vec<String>,
}

impl BackupStats {
    /// Calculate bytes avoided through object reuse during this backup.
    pub fn saved_bytes(&self) -> u64 {
        self.logical_bytes.saturating_sub(self.new_bytes)
    }
}

impl Repository {
    /// Open a repository, creating its layout and versioned configuration when absent.
    pub fn open_or_create(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        fs::create_dir_all(root)
            .with_context(|| format!("failed to create repository {}", root.display()))?;
        fs::create_dir_all(root.join("objects"))?;
        fs::create_dir_all(root.join("snapshots"))?;

        let repository = Self {
            root: root.to_path_buf(),
        };
        let config_path = repository.root.join("config.json");
        if config_path.exists() {
            repository.validate_config()?;
        } else {
            atomic_write_json(
                &config_path,
                &Config {
                    format_version: FORMAT_VERSION,
                },
            )?;
        }
        Ok(repository)
    }

    /// Open and validate an existing repository without changing it.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let repository = Self {
            root: root.as_ref().to_path_buf(),
        };
        repository.validate_config()?;
        if !repository.root.join("objects").is_dir() || !repository.root.join("snapshots").is_dir()
        {
            bail!("invalid repository: objects or snapshots directory is missing");
        }
        Ok(repository)
    }

    /// Scan a source directory, store unique file contents, and atomically write a snapshot.
    pub fn backup(&self, source: impl AsRef<Path>) -> Result<BackupStats> {
        let source = source.as_ref().canonicalize().with_context(|| {
            format!(
                "source directory does not exist: {}",
                source.as_ref().display()
            )
        })?;
        if !source.is_dir() {
            bail!("source is not a directory: {}", source.display());
        }
        let repository_root = self.root.canonicalize()?;
        if repository_root.starts_with(&source) {
            bail!("repository must not be inside the source directory");
        }

        let mut entries = Vec::new();
        let mut stats = BackupStats::default();
        for item in WalkDir::new(&source).follow_links(false) {
            let item = item.with_context(|| format!("failed to scan {}", source.display()))?;
            let path = item.path();
            if path == source {
                continue;
            }
            let relative = path.strip_prefix(&source)?;
            let relative = portable_path(relative)?;
            let file_type = item.file_type();
            if file_type.is_symlink() {
                stats.skipped_symlinks += 1;
                continue;
            }
            if file_type.is_dir() {
                entries.push(SnapshotEntry::Directory { path: relative });
                continue;
            }
            if !file_type.is_file() {
                continue;
            }

            let metadata = item.metadata()?;
            let modified_unix_seconds = metadata
                .modified()
                .ok()
                .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
                .and_then(|value| i64::try_from(value.as_secs()).ok());
            let stored = self.store_object(path)?;
            stats.scanned_files += 1;
            stats.logical_bytes += stored.size;
            if stored.created {
                stats.new_objects += 1;
                stats.new_bytes += stored.size;
            } else {
                stats.reused_objects += 1;
            }
            entries.push(SnapshotEntry::File {
                path: relative,
                size: stored.size,
                modified_unix_seconds,
                hash: stored.hash,
            });
        }
        entries.sort_by(|left, right| entry_path(left).cmp(entry_path(right)));

        let created_at = Utc::now();
        let id = created_at.format("%Y%m%dT%H%M%S%.9fZ").to_string();
        let snapshot = Snapshot {
            format_version: FORMAT_VERSION,
            id: id.clone(),
            created_at,
            source: source
                .to_str()
                .context("source path is not valid UTF-8")?
                .to_owned(),
            entries,
        };
        atomic_write_json(&self.snapshot_path(&id)?, &snapshot)?;
        stats.snapshot_id = id;
        Ok(stats)
    }

    /// Read all snapshots, ordered from newest to oldest.
    pub fn snapshots(&self) -> Result<Vec<Snapshot>> {
        let mut snapshots: Vec<Snapshot> = Vec::new();
        for item in fs::read_dir(self.root.join("snapshots"))? {
            let item = item?;
            if item.path().extension() == Some(OsStr::new("json")) {
                snapshots.push(read_snapshot_file(&item.path())?);
            }
        }
        snapshots.sort_by(|left, right| right.created_at.cmp(&left.created_at));
        Ok(snapshots)
    }

    /// Read one snapshot by identifier and validate its format version.
    pub fn read_snapshot(&self, id: &str) -> Result<Snapshot> {
        let path = self.snapshot_path(id)?;
        read_snapshot_file(&path).with_context(|| format!("snapshot not found or invalid: {id}"))
    }

    /// Restore a snapshot after pre-validating paths, sizes, and hashes.
    pub fn restore(&self, snapshot_id: &str, target: impl AsRef<Path>) -> Result<usize> {
        let snapshot = self.read_snapshot(snapshot_id)?;
        let mut checked_objects = HashMap::new();
        for entry in &snapshot.entries {
            let relative = match entry {
                SnapshotEntry::Directory { path } | SnapshotEntry::File { path, .. } => path,
            };
            validate_relative_path(relative)?;
            if let SnapshotEntry::File { hash, size, .. } = entry {
                if let Some(previous_size) = checked_objects.insert(hash.clone(), *size) {
                    if previous_size != *size {
                        bail!("object {hash}: snapshot entries disagree about its size");
                    }
                    continue;
                }
                let object = self.object_path(hash)?;
                let (actual_hash, actual_size) = hash_file(&object)
                    .with_context(|| format!("missing or unreadable object {hash}"))?;
                if actual_size != *size {
                    bail!("object {hash}: expected {size} bytes, found {actual_size}");
                }
                if actual_hash != *hash {
                    bail!("object {hash}: content hash is {actual_hash}");
                }
            }
        }
        let target = target.as_ref();
        if target.exists() {
            let mut entries = fs::read_dir(target).with_context(|| {
                format!("restore target is not a directory: {}", target.display())
            })?;
            if entries.next().transpose()?.is_some() {
                bail!("restore target is not empty: {}", target.display());
            }
        } else {
            fs::create_dir_all(target)?;
        }

        for entry in &snapshot.entries {
            let relative = match entry {
                SnapshotEntry::Directory { path } | SnapshotEntry::File { path, .. } => path,
            };
            let destination = target.join(relative);
            match entry {
                SnapshotEntry::Directory { .. } => fs::create_dir_all(&destination)?,
                SnapshotEntry::File { hash, size, .. } => {
                    if destination.exists() {
                        bail!("refusing to overwrite {}", destination.display());
                    }
                    if let Some(parent) = destination.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    let object = self.object_path(hash)?;
                    let metadata = object
                        .metadata()
                        .with_context(|| format!("missing object {hash}"))?;
                    if metadata.len() != *size {
                        bail!("object {hash} has an unexpected size; run verify");
                    }
                    fs::copy(&object, &destination)?;
                }
            }
        }
        Ok(snapshot.file_count())
    }

    /// Hash every stored object and compare physical contents with all snapshot references.
    pub fn verify(&self) -> Result<VerificationReport> {
        let mut expected_sizes = HashMap::new();
        let mut report = VerificationReport::default();
        for snapshot in self.snapshots()? {
            for entry in snapshot.entries {
                if let SnapshotEntry::File { hash, size, .. } = entry
                    && let Some(previous_size) = expected_sizes.insert(hash.clone(), size)
                    && previous_size != size
                {
                    report
                        .problems
                        .push(format!("object {hash}: snapshots disagree about its size"));
                }
            }
        }
        report.referenced_objects = expected_sizes.len();

        let objects_root = self.root.join("objects");
        let mut found = HashSet::new();
        for item in WalkDir::new(&objects_root).min_depth(1) {
            let item = item?;
            if !item.file_type().is_file() {
                continue;
            }
            report.checked_objects += 1;
            let relative = item.path().strip_prefix(&objects_root)?;
            let hash = match object_hash_from_relative_path(relative) {
                Some(hash) => hash,
                None => {
                    report.problems.push(format!(
                        "unexpected file in object store: {}",
                        relative.display()
                    ));
                    continue;
                }
            };
            found.insert(hash.clone());
            match hash_file(item.path()) {
                Ok((actual_hash, actual_size)) => {
                    if let Some(expected_size) = expected_sizes.get(&hash)
                        && actual_size != *expected_size
                    {
                        report.problems.push(format!(
                            "object {hash}: expected {expected_size} bytes, found {actual_size}"
                        ));
                    }
                    if actual_hash != hash {
                        report
                            .problems
                            .push(format!("object {hash}: content hash is {actual_hash}"));
                    }
                }
                Err(_) => report
                    .problems
                    .push(format!("object {hash}: missing or unreadable")),
            }
        }

        for hash in expected_sizes.keys() {
            if !found.contains(hash) {
                report
                    .problems
                    .push(format!("object {hash}: missing or unreadable"));
            }
        }
        Ok(report)
    }

    fn validate_config(&self) -> Result<()> {
        let config_path = self.root.join("config.json");
        let config: Config = read_json(&config_path)
            .with_context(|| format!("invalid RustVault repository: {}", self.root.display()))?;
        if config.format_version != FORMAT_VERSION {
            bail!(
                "unsupported repository format version: {}",
                config.format_version
            );
        }
        Ok(())
    }

    fn snapshot_path(&self, id: &str) -> Result<PathBuf> {
        if id.is_empty()
            || !id
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        {
            bail!("invalid snapshot id");
        }
        Ok(self.root.join("snapshots").join(format!("{id}.json")))
    }

    fn store_object(&self, source: &Path) -> Result<StoredObject> {
        let objects = self.root.join("objects");
        let mut temporary = NamedTempFile::new_in(&objects)?;
        let mut input = BufReader::new(
            File::open(source).with_context(|| format!("failed to read {}", source.display()))?,
        );
        let mut hasher = Sha256::new();
        let mut size = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            temporary.write_all(&buffer[..read])?;
            size += u64::try_from(read)?;
        }
        temporary.as_file_mut().sync_all()?;
        let hash = format!("{:x}", hasher.finalize());
        let destination = self.object_path(&hash)?;
        if destination.exists() {
            let existing_size = destination.metadata()?.len();
            if existing_size != size {
                bail!("stored object {hash} has an unexpected size; run verify");
            }
            return Ok(StoredObject {
                hash,
                size,
                created: false,
            });
        }
        fs::create_dir_all(destination.parent().context("object path has no parent")?)?;
        temporary
            .persist(&destination)
            .map_err(|error| error.error)
            .with_context(|| format!("failed to store object {hash}"))?;
        Ok(StoredObject {
            hash,
            size,
            created: true,
        })
    }

    fn object_path(&self, hash: &str) -> Result<PathBuf> {
        if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            bail!("invalid object hash in snapshot: {hash}");
        }
        Ok(self.root.join("objects").join(&hash[..2]).join(&hash[2..]))
    }
}

struct StoredObject {
    hash: String,
    size: u64,
    created: bool,
}

fn entry_path(entry: &SnapshotEntry) -> &str {
    match entry {
        SnapshotEntry::Directory { path } | SnapshotEntry::File { path, .. } => path,
    }
}

fn portable_path(path: &Path) -> Result<String> {
    validate_path_components(path)?;
    path.to_str()
        .context("source contains a path that is not valid UTF-8")
        .map(ToOwned::to_owned)
}

fn validate_relative_path(path: &str) -> Result<()> {
    let path = Path::new(path);
    if path.as_os_str().is_empty() || path.is_absolute() {
        bail!("unsafe path in snapshot: {}", path.display());
    }
    validate_path_components(path)
}

fn validate_path_components(path: &Path) -> Result<()> {
    if path
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        bail!("unsafe path: {}", path.display());
    }
    Ok(())
}

fn atomic_write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let parent = path.parent().context("JSON path has no parent")?;
    fs::create_dir_all(parent)?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut temporary, value)?;
    temporary.write_all(b"\n")?;
    temporary.flush()?;
    temporary.as_file().sync_all()?;
    temporary
        .persist(path)
        .map_err(|error| error.error)
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let file = File::open(path)?;
    serde_json::from_reader(BufReader::new(file)).map_err(Into::into)
}

fn read_snapshot_file(path: &Path) -> Result<Snapshot> {
    let snapshot: Snapshot = read_json(path)?;
    if snapshot.format_version != FORMAT_VERSION {
        bail!(
            "unsupported snapshot format version: {}",
            snapshot.format_version
        );
    }
    Ok(snapshot)
}

fn hash_file(path: &Path) -> Result<(String, u64)> {
    let mut input = BufReader::new(File::open(path)?);
    let mut hasher = Sha256::new();
    let mut size = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += u64::try_from(read)?;
    }
    Ok((format!("{:x}", hasher.finalize()), size))
}

fn object_hash_from_relative_path(path: &Path) -> Option<String> {
    let mut components = path.components();
    let prefix = match components.next()? {
        Component::Normal(value) => value.to_str()?,
        _ => return None,
    };
    let suffix = match components.next()? {
        Component::Normal(value) => value.to_str()?,
        _ => return None,
    };
    if components.next().is_some() || prefix.len() != 2 || suffix.len() != 62 {
        return None;
    }
    let hash = format!("{prefix}{suffix}");
    hash.bytes()
        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        .then_some(hash)
}
