//! RustVault's content-addressed backup engine.
//!
//! The library separates the repository format from the command-line interface so that
//! backup, restore, listing, and verification behavior can be tested independently.
#![warn(missing_docs)]

/// Serializable repository and snapshot data structures.
pub mod model;
/// Repository operations for storing, restoring, and verifying snapshots.
pub mod repository;

pub use repository::{BackupStats, Repository, VerificationReport};
