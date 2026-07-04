use clap::{Parser, Subcommand};
use rustvault::Repository;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "rustvault", about = "Content-addressed incremental backups")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Create a snapshot of a directory
    Backup {
        source: PathBuf,
        #[arg(long)]
        repo: PathBuf,
    },
    /// List available snapshots
    List {
        #[arg(long)]
        repo: PathBuf,
    },
    /// Restore a snapshot into a new directory
    Restore {
        snapshot_id: String,
        target: PathBuf,
        #[arg(long)]
        repo: PathBuf,
    },
    /// Verify every stored object
    Verify {
        #[arg(long)]
        repo: PathBuf,
    },
}

fn main() {
    if let Err(error) = run(Cli::parse()) {
        eprintln!("error: {error:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Commands::Backup { source, repo } => {
            let repository = Repository::open_or_create(repo)?;
            let stats = repository.backup(source)?;
            println!("Snapshot: {}", stats.snapshot_id);
            println!("Scanned files: {}", stats.scanned_files);
            println!("New objects: {}", stats.new_objects);
            println!("Reused objects: {}", stats.reused_objects);
            println!("Logical bytes: {}", stats.logical_bytes);
            println!("New bytes: {}", stats.new_bytes);
            println!("Saved bytes: {}", stats.saved_bytes());
            if stats.skipped_symlinks > 0 {
                eprintln!(
                    "warning: skipped {} symbolic link(s)",
                    stats.skipped_symlinks
                );
            }
        }
        Commands::List { repo } => {
            let repository = Repository::open(repo)?;
            for snapshot in repository.snapshots()? {
                println!(
                    "{}  {}  {} file(s)  {}",
                    snapshot.id,
                    snapshot.created_at.to_rfc3339(),
                    snapshot.file_count(),
                    snapshot.source
                );
            }
        }
        Commands::Restore {
            snapshot_id,
            target,
            repo,
        } => {
            let repository = Repository::open(repo)?;
            let restored = repository.restore(&snapshot_id, target)?;
            println!("Restored files: {restored}");
        }
        Commands::Verify { repo } => {
            let repository = Repository::open(repo)?;
            let report = repository.verify()?;
            if report.problems.is_empty() {
                println!("Verified objects: {}", report.checked_objects);
                println!("Repository is healthy");
            } else {
                for problem in &report.problems {
                    eprintln!("problem: {problem}");
                }
                anyhow::bail!(
                    "verification failed with {} problem(s)",
                    report.problems.len()
                );
            }
        }
    }
    Ok(())
}
