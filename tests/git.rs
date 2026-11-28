use std::{
    fs,
    process::{Command, Output},
};
use tempfile::TempDir;

fn git(dir: &TempDir, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(dir.path())
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
        .status()
        .unwrap();
    assert!(status.success());
}
fn cli(dir: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(dir.path())
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn git_context_is_supplemental_and_read_only() {
    let dir = TempDir::new().unwrap();
    git(&dir, &["init", "-q"]);
    fs::write(dir.path().join("allowed.txt"), "before\n").unwrap();
    git(&dir, &["add", "allowed.txt"]);
    git(&dir, &["commit", "-qm", "fixture"]);
    let start = cli(&dir, &["start", "--git", "--allow", "allowed.txt"]);
    assert_eq!(start.status.code(), Some(0));
    fs::write(dir.path().join("allowed.txt"), "after\n").unwrap();
    let report = cli(&dir, &["check", "--git", "--json"]);
    assert_eq!(report.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(json["verification"], "passed");
    assert_eq!(json["git"]["unstaged"], 1);
    let before = fs::read(dir.path().join(".git/index")).unwrap();
    let output = cli(&dir, &["check", "--git"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(before, fs::read(dir.path().join(".git/index")).unwrap());
}

#[test]
fn unborn_and_nongit_are_handled() {
    let dir = TempDir::new().unwrap();
    assert_eq!(cli(&dir, &["start", "--git"]).status.code(), Some(1));
    git(&dir, &["init", "-q"]);
    assert_eq!(cli(&dir, &["start", "--git"]).status.code(), Some(0));
    fs::write(dir.path().join("new.txt"), "x").unwrap();
    let output = cli(&dir, &["check", "--git", "--json"]);
    assert_eq!(output.status.code(), Some(3));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["git"]["current"]["state"], "unborn");
    assert_eq!(json["git"]["untracked"], 1);
    git(&dir, &["add", "new.txt"]);
    git(&dir, &["commit", "-qm", "first"]);
    let output = cli(&dir, &["check", "--git", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["git"]["branch_changed"], false);
    assert_eq!(json["git"]["state_changed"], true);
    assert_eq!(json["git"]["head_changed"], true);
}

#[test]
fn staged_rename_detached_head_and_nested_boundary() {
    let dir = TempDir::new().unwrap();
    git(&dir, &["init", "-q"]);
    fs::create_dir(dir.path().join("nested")).unwrap();
    fs::write(dir.path().join("nested/old name.txt"), "old\n").unwrap();
    fs::write(dir.path().join("sibling.txt"), "sibling\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-qm", "fixture"]);
    let nested = dir.path().join("nested");
    let start = Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(&nested)
        .args(["start", "--name", "task", "--git"])
        .output()
        .unwrap();
    assert_eq!(start.status.code(), Some(0));
    git(&dir, &["mv", "nested/old name.txt", "nested/new name.txt"]);
    fs::write(dir.path().join("sibling.txt"), "modified\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(&nested)
        .args(["check", "--name", "task", "--git", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let entries = json["git"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["path"], "new name.txt");
    assert_eq!(entries[0]["original_path"], "old name.txt");
    assert_eq!(entries[0]["staged"], true);
    git(
        &dir,
        &[
            "-c",
            "advice.detachedHead=false",
            "checkout",
            "--detach",
            "-q",
        ],
    );
    let output = Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(&nested)
        .args(["check", "--name", "task", "--git", "--json"])
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["git"]["current"]["state"], "detached");
    assert_eq!(json["git"]["branch_changed"], true);
}

#[test]
fn git_environment_overrides_are_ignored() {
    let dir = TempDir::new().unwrap();
    git(&dir, &["init", "-q"]);
    let output = Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(dir.path())
        .args(["start", "--git"])
        .env("GIT_DIR", dir.path().join("missing"))
        .env("GIT_WORK_TREE", dir.path().join("missing"))
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn legacy_session_git_context_is_explicitly_unavailable() {
    let dir = TempDir::new().unwrap();
    git(&dir, &["init", "-q"]);
    assert_eq!(cli(&dir, &["start"]).status.code(), Some(0));
    let output = cli(&dir, &["check", "--git", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(json["git"]["starting"].is_null());
    assert!(json["git"]["branch_changed"].is_null());
}

#[test]
fn head_changes_are_reported_and_no_git_is_required_by_default() {
    let plain = TempDir::new().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(plain.path())
        .args(["start"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let plain2 = TempDir::new().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(plain2.path())
        .args(["start", "--git"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let dir = TempDir::new().unwrap();
    git(&dir, &["init", "-q"]);
    fs::write(dir.path().join("a.txt"), "old").unwrap();
    git(&dir, &["add", "a.txt"]);
    git(&dir, &["commit", "-qm", "old"]);
    assert_eq!(
        cli(&dir, &["start", "--name", "task", "--git"])
            .status
            .code(),
        Some(0)
    );
    fs::write(dir.path().join("a.txt"), "new").unwrap();
    git(&dir, &["add", "a.txt"]);
    git(&dir, &["commit", "-qm", "new"]);
    let index_before = fs::read(dir.path().join(".git/index")).unwrap();
    let head_before = fs::read(dir.path().join(".git/HEAD")).unwrap();
    let output = cli(&dir, &["check", "--name", "task", "--git", "--json"]);
    assert_eq!(output.status.code(), Some(3));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["git"]["head_changed"], true);
    assert_eq!(
        index_before,
        fs::read(dir.path().join(".git/index")).unwrap()
    );
    assert_eq!(head_before, fs::read(dir.path().join(".git/HEAD")).unwrap());
}

#[test]
fn linked_worktree_and_conflicts_are_reported() {
    let dir = TempDir::new().unwrap();
    git(&dir, &["init", "-q"]);
    fs::write(dir.path().join("conflict.txt"), "base\n").unwrap();
    git(&dir, &["add", "conflict.txt"]);
    git(&dir, &["commit", "-qm", "base"]);
    git(&dir, &["branch", "side"]);
    let worktree = dir.path().join("worktree");
    git(
        &dir,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            worktree.to_str().unwrap(),
        ],
    );
    let output = Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(&worktree)
        .args(["start", "--git"])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::write(dir.path().join("conflict.txt"), "main\n").unwrap();
    git(&dir, &["add", "conflict.txt"]);
    git(&dir, &["commit", "-qm", "main"]);
    git(&dir, &["branch", "first-line"]);
    git(&dir, &["checkout", "-q", "side"]);
    fs::write(dir.path().join("conflict.txt"), "side\n").unwrap();
    git(&dir, &["add", "conflict.txt"]);
    git(&dir, &["commit", "-qm", "side"]);
    let start = cli(&dir, &["start", "--git"]);
    assert_eq!(start.status.code(), Some(0));
    let merge = Command::new("git")
        .current_dir(dir.path())
        .args([
            "merge",
            "--no-edit",
            "-q",
            "--no-commit",
            "--no-ff",
            "first-line",
        ])
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
        .output()
        .unwrap();
    assert!(!merge.status.success());
    let output = cli(&dir, &["check", "--git", "--json"]);
    assert_eq!(output.status.code(), Some(3));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["git"]["conflicted"], 1);
}
