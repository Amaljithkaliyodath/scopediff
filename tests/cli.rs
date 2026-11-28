use std::{
    fs,
    process::{Command, Output},
};
use tempfile::TempDir;

fn run(dir: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(dir.path())
        .args(args)
        .output()
        .unwrap()
}
fn code(output: &Output) -> i32 {
    output.status.code().unwrap()
}

#[test]
fn missing_session_is_actionable_for_each_command() {
    let d = TempDir::new().unwrap();
    for args in [
        &["status"][..],
        &["check"][..],
        &["check", "--json"][..],
        &["reset", "--yes"][..],
    ] {
        let output = run(&d, args);
        assert_eq!(code(&output), 1);
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("No active ScopeDiff session."));
        assert!(error.contains("scopediff start --allow <path>"));
    }
    fs::create_dir(d.path().join(".scopediff")).unwrap();
    let output = run(&d, &["status"]);
    assert_eq!(code(&output), 1);
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("No active ScopeDiff session.")
    );
}

#[test]
fn invalid_metadata_is_not_reported_as_missing() {
    let d = TempDir::new().unwrap();
    fs::write(d.path().join(".scopediff"), "not a directory").unwrap();
    let output = run(&d, &["status"]);
    assert_eq!(code(&output), 1);
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("unsafe .scopediff metadata directory"));
    assert!(!error.contains("No active ScopeDiff session"));
}

#[test]
fn lifecycle_exit_codes_and_json() {
    let d = TempDir::new().unwrap();
    fs::write(d.path().join("allowed.txt"), "old").unwrap();
    assert_eq!(code(&run(&d, &["check"])), 1);
    assert_eq!(code(&run(&d, &["--bad"])), 2);
    assert_eq!(code(&run(&d, &["start", "--allow", "allowed.txt"])), 0);
    let before = fs::read(d.path().join(".scopediff/baseline.json")).unwrap();
    let duplicate = run(&d, &["start"]);
    assert_eq!(code(&duplicate), 1);
    assert!(
        String::from_utf8(duplicate.stderr)
            .unwrap()
            .contains("active baseline already exists")
    );
    assert_eq!(
        fs::read(d.path().join(".scopediff/baseline.json")).unwrap(),
        before
    );
    assert_eq!(code(&run(&d, &["status"])), 0);
    fs::write(d.path().join("allowed.txt"), "new").unwrap();
    assert_eq!(code(&run(&d, &["check"])), 0);
    fs::write(d.path().join("outside.txt"), "x").unwrap();
    let output = run(&d, &["check", "--json"]);
    assert_eq!(code(&output), 3);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["out_of_scope_changes"], 1);
    assert_eq!(
        json,
        serde_json::json!({"changes": [{"path":"allowed.txt", "kind":"modified", "in_scope":true}, {"path":"outside.txt", "kind":"added", "in_scope":false}], "total_changes":2, "out_of_scope_changes":1, "verification":"failed"})
    );
    let text = run(&d, &["check"]);
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains("In-scope changes: 1"));
    assert!(text.contains("Out-of-scope changes: 1"));
    fs::remove_file(d.path().join("allowed.txt")).unwrap();
    let output = run(&d, &["check", "--json"]);
    assert!(String::from_utf8_lossy(&output.stdout).contains("deleted"));
    assert_eq!(code(&run(&d, &["reset"])), 1);
    fs::write(d.path().join(".scopediff/session.txt"), "legacy").unwrap();
    fs::write(d.path().join(".scopediff/unrelated.txt"), "keep").unwrap();
    assert_eq!(code(&run(&d, &["reset", "--yes"])), 0);
    assert_eq!(
        fs::read_to_string(d.path().join(".scopediff/session.txt")).unwrap(),
        "legacy"
    );
    assert_eq!(
        fs::read_to_string(d.path().join("outside.txt")).unwrap(),
        "x"
    );
    assert_eq!(
        fs::read_to_string(d.path().join(".scopediff/unrelated.txt")).unwrap(),
        "keep"
    );
}

#[cfg(windows)]
#[test]
fn hard_linked_baseline_is_rejected_without_modifying_sentinel() {
    let d = TempDir::new().unwrap();
    let external = TempDir::new().unwrap();
    let sentinel = external.path().join("sentinel");
    fs::write(&sentinel, "external data").unwrap();
    fs::create_dir(d.path().join(".scopediff")).unwrap();
    fs::hard_link(&sentinel, d.path().join(".scopediff/baseline.json")).unwrap();
    for args in [&["start"][..], &["check"][..], &["reset", "--yes"][..]] {
        assert_eq!(code(&run(&d, args)), 1);
    }
    assert_eq!(fs::read_to_string(&sentinel).unwrap(), "external data");
    assert!(d.path().join(".scopediff/baseline.json").exists());
}

#[cfg(windows)]
#[test]
fn linked_baseline_is_rejected_when_symlinks_available() {
    use std::os::windows::fs::symlink_file;
    let d = TempDir::new().unwrap();
    let external = TempDir::new().unwrap();
    let sentinel = external.path().join("sentinel");
    fs::write(&sentinel, "sentinel").unwrap();
    fs::create_dir(d.path().join(".scopediff")).unwrap();
    if let Err(error) = symlink_file(&sentinel, d.path().join(".scopediff/baseline.json")) {
        if error.raw_os_error() == Some(1314) {
            eprintln!("Windows symlink test skipped: privilege unavailable");
            return;
        }
        panic!("failed to create symlink: {error}");
    }
    let output = run(&d, &["check"]);
    assert_eq!(code(&output), 1);
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("unsafe baseline: expected a regular, non-linked file")
    );
    assert_eq!(code(&run(&d, &["reset", "--yes"])), 1);
    assert_eq!(fs::read_to_string(sentinel).unwrap(), "sentinel");
}

#[test]
fn corrupt_and_unsafe_baselines_fail() {
    let d = TempDir::new().unwrap();
    assert_eq!(code(&run(&d, &["start", "--allow", "../outside"])), 1);
    assert_eq!(code(&run(&d, &["start"])), 0);
    fs::write(d.path().join(".scopediff/baseline.json"), "{").unwrap();
    let output = run(&d, &["check"]);
    assert_eq!(code(&output), 1);
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("invalid baseline JSON")
    );
}

#[test]
fn simultaneous_starts_never_replace_a_baseline() {
    let d = TempDir::new().unwrap();
    let mut a = Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(d.path())
        .args(["start", "--allow", "a"])
        .spawn()
        .unwrap();
    let mut b = Command::new(env!("CARGO_BIN_EXE_scopediff"))
        .current_dir(d.path())
        .args(["start", "--allow", "b"])
        .spawn()
        .unwrap();
    let codes = [
        a.wait().unwrap().code().unwrap(),
        b.wait().unwrap().code().unwrap(),
    ];
    assert!(codes.contains(&0) && codes.contains(&1));
    assert_eq!(code(&run(&d, &["status"])), 0);
}

#[cfg(windows)]
#[test]
fn junction_metadata_cannot_redirect_reset() {
    let d = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("baseline.json"), "sentinel").unwrap();
    let status = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(d.path().join(".scopediff"))
        .arg(outside.path())
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(code(&run(&d, &["reset", "--yes"])), 1);
    assert_eq!(
        fs::read_to_string(outside.path().join("baseline.json")).unwrap(),
        "sentinel"
    );
    fs::remove_dir(d.path().join(".scopediff")).unwrap();
}

#[test]
fn rejects_malformed_baseline_fields() {
    let d = TempDir::new().unwrap();
    assert_eq!(code(&run(&d, &["start"])), 0);
    let path = d.path().join(".scopediff/baseline.json");
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (key, value) in [
        ("schema_version", serde_json::json!(999)),
        ("hash_algorithm", serde_json::json!("md5")),
        ("file_count", serde_json::json!(3)),
        ("project_root", serde_json::json!("other")),
    ] {
        let mut bad = original.clone();
        bad[key] = value;
        fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert_eq!(code(&run(&d, &["check"])), 1, "{key}");
    }
    let mut bad = original.clone();
    bad["files"] = serde_json::json!([{ "path": "../escape", "hash": "a".repeat(64) }]);
    bad["file_count"] = 1.into();
    fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert_eq!(code(&run(&d, &["check"])), 1);
    bad["files"] = serde_json::json!([{ "path": "file", "hash": "bad" }]);
    fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert_eq!(code(&run(&d, &["check"])), 1);
    bad["files"] = serde_json::json!([{ "path": "file", "hash": "a".repeat(64) }, { "path": "file", "hash": "a".repeat(64) }]);
    bad["file_count"] = 2.into();
    fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert_eq!(code(&run(&d, &["check"])), 1);
}

#[cfg(unix)]
#[test]
fn linked_metadata_and_baseline_are_rejected() {
    use std::os::unix::fs::symlink;
    let d = TempDir::new().unwrap();
    let external = TempDir::new().unwrap();
    fs::write(external.path().join("baseline.json"), "sentinel").unwrap();
    symlink(external.path(), d.path().join(".scopediff")).unwrap();
    assert_eq!(code(&run(&d, &["reset", "--yes"])), 1);
    assert_eq!(
        fs::read_to_string(external.path().join("baseline.json")).unwrap(),
        "sentinel"
    );
    fs::remove_file(d.path().join(".scopediff")).unwrap();
    fs::create_dir(d.path().join(".scopediff")).unwrap();
    symlink(
        external.path().join("baseline.json"),
        d.path().join(".scopediff/baseline.json"),
    )
    .unwrap();
    assert_eq!(code(&run(&d, &["reset", "--yes"])), 1);
}
