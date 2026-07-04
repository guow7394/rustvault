use assert_cmd::Command;
use predicates::prelude::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::Path;

#[test]
fn help_lists_all_commands() {
    let mut command = Command::cargo_bin("rustvault").expect("binary exists");

    command
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("backup"))
        .stdout(predicate::str::contains("list"))
        .stdout(predicate::str::contains("restore"))
        .stdout(predicate::str::contains("verify"));
}

#[test]
fn backup_creates_snapshot_and_deduplicates_content() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    fs::create_dir_all(source.join("空目录")).expect("create source tree");
    fs::write(source.join("first.txt"), b"same content").expect("write first file");
    fs::write(source.join("副本.txt"), b"same content").expect("write duplicate file");

    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success()
        .stdout(predicate::str::contains("Scanned files: 2"))
        .stdout(predicate::str::contains("New objects: 1"))
        .stdout(predicate::str::contains("Reused objects: 1"));

    assert_eq!(regular_file_count(&repo.join("objects")), 1);
    assert_eq!(regular_file_count(&repo.join("snapshots")), 1);

    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success()
        .stdout(predicate::str::contains("New objects: 0"))
        .stdout(predicate::str::contains("Reused objects: 2"));

    assert_eq!(regular_file_count(&repo.join("objects")), 1);
    assert_eq!(regular_file_count(&repo.join("snapshots")), 2);
}

#[test]
fn list_and_restore_preserve_two_snapshot_versions() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    fs::create_dir_all(source.join("nested/empty")).expect("create source tree");
    fs::write(source.join("nested/数据.txt"), b"version one").expect("write first version");

    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success();
    let first_snapshot = snapshot_ids(&repo)[0].clone();

    fs::write(source.join("nested/数据.txt"), b"version two").expect("write second version");
    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success();
    let snapshots = snapshot_ids(&repo);
    let second_snapshot = snapshots[1].clone();

    rustvault()
        .args(["list", "--repo", path(&repo)])
        .assert()
        .success()
        .stdout(predicate::str::contains(&first_snapshot))
        .stdout(predicate::str::contains("1 file(s)"))
        .stdout(predicate::str::contains(path(&source)));

    let restored = temp.path().join("restored");
    rustvault()
        .args([
            "restore",
            &first_snapshot,
            path(&restored),
            "--repo",
            path(&repo),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Restored files: 1"));

    assert_eq!(
        fs::read(restored.join("nested/数据.txt")).expect("read restored file"),
        b"version one"
    );
    assert!(restored.join("nested/empty").is_dir());
    assert_restored_hashes_match_snapshot(&repo, &first_snapshot, &restored);

    let restored_second = temp.path().join("restored-second");
    rustvault()
        .args([
            "restore",
            &second_snapshot,
            path(&restored_second),
            "--repo",
            path(&repo),
        ])
        .assert()
        .success();
    assert_eq!(
        fs::read(restored_second.join("nested/数据.txt")).expect("read second restored file"),
        b"version two"
    );
    assert_restored_hashes_match_snapshot(&repo, &second_snapshot, &restored_second);
}

#[test]
fn restore_rejects_a_nonempty_target() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    let target = temp.path().join("target");
    fs::create_dir_all(&source).expect("create source");
    fs::create_dir_all(&target).expect("create target");
    fs::write(source.join("file.txt"), b"content").expect("write source");
    fs::write(target.join("keep.txt"), b"do not overwrite").expect("write target");
    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success();
    let snapshot = snapshot_ids(&repo)[0].clone();

    rustvault()
        .args(["restore", &snapshot, path(&target), "--repo", path(&repo)])
        .assert()
        .failure()
        .stderr(predicate::str::contains("target is not empty"));

    assert_eq!(
        fs::read(target.join("keep.txt")).unwrap(),
        b"do not overwrite"
    );
}

#[test]
fn verify_detects_same_size_content_corruption() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    fs::create_dir_all(&source).expect("create source");
    fs::write(source.join("file.txt"), b"original").expect("write source");
    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success();

    rustvault()
        .args(["verify", "--repo", path(&repo)])
        .assert()
        .success()
        .stdout(predicate::str::contains("Repository is healthy"));

    let object = walkdir::WalkDir::new(repo.join("objects"))
        .into_iter()
        .filter_map(Result::ok)
        .find(|entry| entry.file_type().is_file())
        .expect("stored object")
        .into_path();
    fs::write(object, b"tampered").expect("corrupt object with same-size content");

    rustvault()
        .args(["verify", "--repo", path(&repo)])
        .assert()
        .failure()
        .stderr(predicate::str::contains("content hash"))
        .stderr(predicate::str::contains("verification failed"));
}

#[test]
fn restore_refuses_same_size_content_corruption_before_creating_target() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    let restored = temp.path().join("restored");
    fs::create_dir_all(&source).expect("create source");
    fs::write(source.join("file.txt"), b"original").expect("write source");
    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success();
    let snapshot = snapshot_ids(&repo)[0].clone();
    let object = stored_objects(&repo).remove(0);
    fs::write(object, b"tampered").expect("corrupt object with same-size content");

    rustvault()
        .args(["restore", &snapshot, path(&restored), "--repo", path(&repo)])
        .assert()
        .failure()
        .stderr(predicate::str::contains("content hash"));

    assert!(!restored.exists());
}

#[test]
fn restore_rejects_path_traversal_from_a_tampered_snapshot() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    fs::create_dir_all(&source).expect("create source");
    fs::write(source.join("file.txt"), b"content").expect("write source");
    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success();

    let snapshot_id = snapshot_ids(&repo)[0].clone();
    let snapshot_path = repo.join("snapshots").join(format!("{snapshot_id}.json"));
    let mut snapshot: serde_json::Value =
        serde_json::from_slice(&fs::read(&snapshot_path).unwrap()).unwrap();
    snapshot["entries"][0]["path"] = serde_json::Value::String("../escape.txt".into());
    fs::write(
        &snapshot_path,
        serde_json::to_vec_pretty(&snapshot).unwrap(),
    )
    .unwrap();

    let restored = temp.path().join("restored");
    rustvault()
        .args([
            "restore",
            &snapshot_id,
            path(&restored),
            "--repo",
            path(&repo),
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unsafe path"));

    assert!(!temp.path().join("escape.txt").exists());
    assert!(!restored.exists());
}

#[test]
fn verify_reports_a_missing_object() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    fs::create_dir_all(&source).expect("create source");
    fs::write(source.join("file.txt"), b"content").expect("write source");
    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success();
    let object = walkdir::WalkDir::new(repo.join("objects"))
        .into_iter()
        .filter_map(Result::ok)
        .find(|entry| entry.file_type().is_file())
        .expect("stored object")
        .into_path();
    fs::remove_file(object).expect("remove object");

    rustvault()
        .args(["verify", "--repo", path(&repo)])
        .assert()
        .failure()
        .stderr(predicate::str::contains("missing or unreadable"));
}

#[test]
fn verify_checks_unreferenced_objects_left_by_an_interrupted_backup() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    fs::create_dir_all(&source).expect("create source");
    fs::write(source.join("file.txt"), b"content").expect("write source");
    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success();

    let orphan_hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let orphan = repo
        .join("objects")
        .join(&orphan_hash[..2])
        .join(&orphan_hash[2..]);
    fs::create_dir_all(orphan.parent().unwrap()).unwrap();
    fs::write(orphan, b"orphaned partial content").unwrap();

    rustvault()
        .args(["verify", "--repo", path(&repo)])
        .assert()
        .failure()
        .stderr(predicate::str::contains(orphan_hash))
        .stderr(predicate::str::contains("content hash"));
}

#[test]
fn list_rejects_an_unsupported_snapshot_format() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    fs::create_dir_all(&source).expect("create source");
    fs::write(source.join("file.txt"), b"content").expect("write source");
    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success();
    let snapshot_id = snapshot_ids(&repo)[0].clone();
    let snapshot_path = repo.join("snapshots").join(format!("{snapshot_id}.json"));
    let mut snapshot: serde_json::Value =
        serde_json::from_slice(&fs::read(&snapshot_path).unwrap()).unwrap();
    snapshot["format_version"] = serde_json::Value::from(99);
    fs::write(snapshot_path, serde_json::to_vec_pretty(&snapshot).unwrap()).unwrap();

    rustvault()
        .args(["list", "--repo", path(&repo)])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "unsupported snapshot format version",
        ));
}

#[test]
fn list_reports_an_invalid_repository() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let invalid_repo = temp.path().join("not-a-vault");
    fs::create_dir_all(&invalid_repo).expect("create invalid repository");

    rustvault()
        .args(["list", "--repo", path(&invalid_repo)])
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid RustVault repository"));
}

#[test]
fn restore_reports_an_invalid_snapshot_id() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    fs::create_dir_all(&source).expect("create source");
    fs::write(source.join("file.txt"), b"content").expect("write source");
    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success();

    rustvault()
        .args([
            "restore",
            "../outside",
            path(&temp.path().join("restored")),
            "--repo",
            path(&repo),
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid snapshot id"));
}

#[cfg(unix)]
#[test]
fn backup_reports_an_unreadable_file() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    let unreadable = source.join("secret.txt");
    fs::create_dir_all(&source).expect("create source");
    fs::write(&unreadable, b"secret").expect("write source");
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000))
        .expect("remove read permission");

    let assertion = rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .failure();
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o600))
        .expect("restore read permission");
    assertion.stderr(predicate::str::contains("failed to read"));
}

#[cfg(unix)]
#[test]
fn backup_skips_symbolic_links_with_a_warning() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().expect("temporary directory");
    let source = temp.path().join("source");
    let repo = temp.path().join("vault");
    fs::create_dir_all(&source).expect("create source");
    fs::write(source.join("real.txt"), b"content").expect("write source");
    symlink("real.txt", source.join("link.txt")).expect("create symbolic link");

    rustvault()
        .args(["backup", path(&source), "--repo", path(&repo)])
        .assert()
        .success()
        .stdout(predicate::str::contains("Scanned files: 1"))
        .stderr(predicate::str::contains("skipped 1 symbolic link"));
}

fn rustvault() -> Command {
    Command::cargo_bin("rustvault").expect("binary exists")
}

fn path(path: &Path) -> &str {
    path.to_str().expect("test path is UTF-8")
}

fn regular_file_count(root: &Path) -> usize {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .count()
}

fn stored_objects(repo: &Path) -> Vec<std::path::PathBuf> {
    walkdir::WalkDir::new(repo.join("objects"))
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(walkdir::DirEntry::into_path)
        .collect()
}

fn snapshot_ids(repo: &Path) -> Vec<String> {
    let mut ids: Vec<_> = fs::read_dir(repo.join("snapshots"))
        .expect("read snapshots")
        .map(|entry| {
            entry
                .expect("snapshot entry")
                .path()
                .file_stem()
                .expect("snapshot file stem")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    ids.sort();
    ids
}

fn assert_restored_hashes_match_snapshot(repo: &Path, snapshot_id: &str, restored: &Path) {
    let snapshot_path = repo.join("snapshots").join(format!("{snapshot_id}.json"));
    let snapshot: serde_json::Value =
        serde_json::from_slice(&fs::read(snapshot_path).unwrap()).unwrap();
    for entry in snapshot["entries"].as_array().unwrap() {
        if entry["kind"] == "file" {
            let relative = entry["path"].as_str().unwrap();
            let expected = entry["hash"].as_str().unwrap();
            assert_eq!(sha256(&restored.join(relative)), expected);
        }
    }
}

fn sha256(path: &Path) -> String {
    let mut file = fs::File::open(path).expect("open restored file");
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 8192];
    loop {
        let read = file.read(&mut buffer).expect("read restored file");
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    format!("{:x}", hasher.finalize())
}
