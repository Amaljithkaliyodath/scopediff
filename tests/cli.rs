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
fn named_sessions_and_history_are_independent() {
    let d = TempDir::new().unwrap();
    fs::write(d.path().join("a.txt"), "a\n").unwrap();
    fs::write(d.path().join("b.txt"), "b\n").unwrap();
    let list = run(&d, &["list", "--json"]);
    assert_eq!(code(&list), 0);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&list.stdout).unwrap(),
        serde_json::json!([])
    );
    assert_eq!(code(&run(&d, &["start", "--allow", "a.txt"])), 0);
    assert_eq!(
        code(&run(
            &d,
            &[
                "start",
                "--name",
                "contact",
                "--allow",
                "b.txt",
                "--capture-content"
            ]
        )),
        0
    );
    assert_eq!(code(&run(&d, &["start", "--name", "contact"])), 1);
    let list = run(&d, &["list", "--json"]);
    let sessions: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(sessions.as_array().unwrap().len(), 2);
    assert_eq!(sessions[0]["name"], "contact");
    assert_eq!(sessions[0]["content_capture"], true);
    assert_eq!(sessions[1]["name"], "default");
    fs::write(d.path().join("b.txt"), "changed\n").unwrap();
    assert_eq!(code(&run(&d, &["check"])), 3);
    let named = run(&d, &["check", "--name", "contact", "--diff", "--json"]);
    assert_eq!(code(&named), 0);
    let json: serde_json::Value = serde_json::from_slice(&named.stdout).unwrap();
    assert_eq!(json["changes"][0]["in_scope"], true);
    assert_eq!(json["changes"][0]["detail"]["available"], true);
    let history = run(&d, &["history", "--name", "contact", "--json"]);
    let records: serde_json::Value = serde_json::from_slice(&history.stdout).unwrap();
    assert_eq!(records.as_array().unwrap().len(), 1);
    assert!(!String::from_utf8(history.stdout).unwrap().contains("b.txt"));
    assert_eq!(code(&run(&d, &["reset", "--name", "contact", "--yes"])), 0);
    assert_eq!(code(&run(&d, &["status", "--name", "contact"])), 1);
    assert_eq!(code(&run(&d, &["status"])), 0);
    assert_eq!(code(&run(&d, &["history", "--clear"])), 1);
    assert_eq!(code(&run(&d, &["history", "--clear", "--yes"])), 0);
    assert_eq!(code(&run(&d, &["status"])), 0);
}

#[test]
fn invalid_names_and_session_cap_are_enforced() {
    let d = TempDir::new().unwrap();
    for name in ["default", "../escape", "CON", "com1", "a.b", "has space"] {
        assert_eq!(code(&run(&d, &["start", "--name", name])), 1, "{name}");
    }
    for i in 0..10 {
        assert_eq!(code(&run(&d, &["start", "--name", &format!("s{i}")])), 0);
    }
    assert_eq!(code(&run(&d, &["start", "--name", "overflow"])), 1);
    assert_eq!(code(&run(&d, &["reset", "--name", "s0", "--yes"])), 0);
    assert_eq!(code(&run(&d, &["start", "--name", "overflow"])), 0);
}

#[test]
fn concurrent_checks_preserve_history_records() {
    let d = TempDir::new().unwrap();
    assert_eq!(code(&run(&d, &["start"])), 0);
    let mut children: Vec<_> = (0..8)
        .map(|_| {
            Command::new(env!("CARGO_BIN_EXE_scopediff"))
                .current_dir(d.path())
                .args(["check"])
                .spawn()
                .unwrap()
        })
        .collect();
    for child in &mut children {
        assert_eq!(child.wait().unwrap().code(), Some(0));
    }
    let output = run(&d, &["history", "--json", "--limit", "20"]);
    let records: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(records.as_array().unwrap().len(), 8);
}

#[test]
fn history_failure_warns_without_changing_verification() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(code(&run(&d, &["start"])), 0);
    fs::create_dir(d.path().join(".scopediff/history.json")).unwrap();
    let output = run(&d, &["check", "--json"]);
    assert_eq!(code(&output), 0);
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("could not record verification history")
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()["verification"],
        "passed"
    );
}

#[test]
fn named_hard_link_is_rejected_without_touching_external_data() {
    let d = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    let sentinel = outside.path().join("external");
    fs::write(&sentinel, "do not change").unwrap();
    fs::create_dir_all(d.path().join(".scopediff/sessions")).unwrap();
    fs::hard_link(&sentinel, d.path().join(".scopediff/sessions/linked.json")).unwrap();
    assert_eq!(code(&run(&d, &["check", "--name", "linked"])), 1);
    assert_eq!(code(&run(&d, &["reset", "--name", "linked", "--yes"])), 1);
    assert_eq!(fs::read_to_string(&sentinel).unwrap(), "do not change");
}

#[test]
fn concurrent_session_starts_cannot_exceed_limit() {
    let d = tempfile::tempdir().unwrap();
    let children: Vec<_> = (0..12)
        .map(|i| {
            Command::new(env!("CARGO_BIN_EXE_scopediff"))
                .current_dir(d.path())
                .args(["start", "--name", &format!("s{i}")])
                .spawn()
                .unwrap()
        })
        .collect();
    let successes = children
        .into_iter()
        .map(|mut child| child.wait().unwrap())
        .filter(|status| status.code() == Some(0))
        .count();
    assert_eq!(successes, 10);
    let list = run(&d, &["list", "--json"]);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&list.stdout)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        10
    );
}

#[test]
fn encoding_secrets_controls_and_diff_limits() {
    let d = TempDir::new().unwrap();
    fs::write(d.path().join("invalid.txt"), [0xff]).unwrap();
    fs::write(d.path().join("becomes.txt"), "text\n").unwrap();
    fs::write(d.path().join("control.txt"), "old\n").unwrap();
    fs::write(d.path().join("lines.txt"), "same\n".repeat(400)).unwrap();
    fs::write(d.path().join("empty.txt"), "").unwrap();
    assert_eq!(code(&run(&d, &["start", "--capture-content"])), 0);
    fs::write(d.path().join("invalid.txt"), "valid").unwrap();
    fs::write(d.path().join("becomes.txt"), [0xff]).unwrap();
    fs::write(d.path().join("control.txt"), "\x1b[31mchanged\r\n").unwrap();
    fs::write(d.path().join("lines.txt"), "other\n".repeat(400)).unwrap();
    fs::write(d.path().join("empty.txt"), "one\n").unwrap();
    fs::write(d.path().join("ADDED.SECRET"), "hidden-sensitive-value").unwrap();
    let output = run(&d, &["check", "--diff", "--json"]);
    assert_eq!(code(&output), 3);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains("hidden-sensitive-value"));
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let changes = json["changes"].as_array().unwrap();
    let item = |name: &str| changes.iter().find(|x| x["path"] == name).unwrap();
    assert_eq!(
        item("invalid.txt")["detail"]["reason"],
        "file is not UTF-8 text"
    );
    assert_eq!(
        item("becomes.txt")["detail"]["reason"],
        "file is not UTF-8 text"
    );
    assert_eq!(
        item("ADDED.SECRET")["detail"]["reason"],
        "sensitive filename"
    );
    assert_eq!(
        item("lines.txt")["detail"]["reason"],
        "diff computation limit exceeded"
    );
    assert!(item("lines.txt")["detail"]["added_lines"].is_null());
    assert_eq!(item("empty.txt")["detail"]["added_lines"], 1);
    let diff = item("control.txt")["detail"]["unified_diff"]
        .as_str()
        .unwrap();
    assert!(!diff.contains('\x1b'));
    assert!(diff.contains("\\u{1b}"));
    assert_eq!(item("control.txt")["detail"]["added_lines"], 1);
    assert_eq!(item("control.txt")["detail"]["removed_lines"], 1);
    let terminal = run(&d, &["check", "--diff"]);
    assert!(!terminal.stdout.contains(&0x1b));
    assert!(
        !String::from_utf8(terminal.stdout)
            .unwrap()
            .contains("hidden-sensitive-value")
    );
}

#[test]
fn oversized_and_invalid_capture_metadata_are_rejected() {
    let d = TempDir::new().unwrap();
    fs::write(d.path().join("a"), "abc").unwrap();
    assert_eq!(code(&run(&d, &["start", "--capture-content"])), 0);
    let path = d.path().join(".scopediff/baseline.json");
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for bad in [serde_json::json!("../escape"), serde_json::json!("other")] {
        let mut snapshot = original.clone();
        snapshot["capture"]["files"][0]["path"] = bad;
        fs::write(&path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
        assert_eq!(code(&run(&d, &["check"])), 1);
    }
    let mut snapshot = original.clone();
    snapshot["capture"]["files"][0]["content"] = serde_json::json!("changed");
    fs::write(&path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
    assert_eq!(code(&run(&d, &["check"])), 1);
    let mut snapshot = original.clone();
    snapshot["schema_version"] = 999.into();
    fs::write(&path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
    assert!(
        String::from_utf8(run(&d, &["check"]).stderr)
            .unwrap()
            .contains("unsupported baseline schema")
    );
    let file = fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&path)
        .unwrap();
    file.set_len(128 * 1024 * 1024 + 1).unwrap();
    drop(file);
    let result = run(&d, &["check"]);
    assert_eq!(code(&result), 1);
    assert!(
        String::from_utf8(result.stderr)
            .unwrap()
            .contains("baseline exceeds size limit")
    );
}

#[test]
fn capture_reset_preserves_unrelated_metadata() {
    let d = TempDir::new().unwrap();
    assert_eq!(code(&run(&d, &["start", "--capture-content"])), 0);
    fs::write(d.path().join(".scopediff/session.txt"), "legacy").unwrap();
    fs::write(d.path().join(".scopediff/other"), "keep").unwrap();
    assert_eq!(code(&run(&d, &["reset", "--yes"])), 0);
    assert_eq!(
        fs::read_to_string(d.path().join(".scopediff/session.txt")).unwrap(),
        "legacy"
    );
    assert_eq!(
        fs::read_to_string(d.path().join(".scopediff/other")).unwrap(),
        "keep"
    );
}

#[test]
fn expanded_control_output_is_truncated() {
    let d = TempDir::new().unwrap();
    fs::write(d.path().join("a"), "old\n").unwrap();
    assert_eq!(code(&run(&d, &["start", "--capture-content"])), 0);
    fs::write(d.path().join("a"), "\x1b".repeat(50_000)).unwrap();
    let result = run(&d, &["check", "--diff", "--json"]);
    assert_eq!(code(&result), 3);
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["changes"][0]["detail"]["truncated"], true);
    assert!(report["changes"][0]["detail"]["unified_diff"].is_null());
}

#[test]
fn report_stops_detailed_processing_after_128_changes() {
    let d = TempDir::new().unwrap();
    assert_eq!(code(&run(&d, &["start", "--capture-content"])), 0);
    for i in 0..130 {
        fs::write(d.path().join(format!("file{i:03}")), "added\n").unwrap();
    }
    let out = run(&d, &["check", "--diff", "--json"]);
    assert_eq!(code(&out), 3);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        json["changes"][128]["detail"]["reason"],
        "report detail limit exceeded"
    );
    assert!(json["changes"][128]["detail"]["added_lines"].is_null());
}

#[cfg(unix)]
#[test]
fn control_characters_in_paths_are_escaped() {
    let d = TempDir::new().unwrap();
    let name = "unsafe\x1b\nname";
    fs::write(d.path().join(name), "old").unwrap();
    assert_eq!(code(&run(&d, &["start", "--capture-content"])), 0);
    fs::write(d.path().join(name), "new").unwrap();
    let out = run(&d, &["check", "--diff"]);
    assert!(!out.stdout.contains(&0x1b));
    assert!(String::from_utf8(out.stdout).unwrap().contains("\\n"));
}

#[test]
fn captured_content_reports_changes_and_skips_secrets() {
    let d = TempDir::new().unwrap();
    fs::write(d.path().join("allowed.txt"), "old\nkeep\n").unwrap();
    fs::write(d.path().join("secret.key"), "private-key-data").unwrap();
    fs::write(d.path().join("binary.bin"), [0, 1]).unwrap();
    let start = run(
        &d,
        &["start", "--allow", "allowed.txt", "--capture-content"],
    );
    assert_eq!(code(&start), 0);
    let saved = fs::read_to_string(d.path().join(".scopediff/baseline.json")).unwrap();
    assert!(!saved.contains("private-key-data"));
    fs::write(d.path().join("allowed.txt"), "new\nkeep\n").unwrap();
    fs::write(d.path().join("secret.key"), "new-secret").unwrap();
    fs::write(d.path().join("binary.bin"), [0, 2]).unwrap();
    fs::write(d.path().join("added.txt"), "added\n").unwrap();
    let output = run(&d, &["check", "--diff", "--json"]);
    assert_eq!(code(&output), 3);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let changes = json["changes"].as_array().unwrap();
    let allowed = changes.iter().find(|c| c["path"] == "allowed.txt").unwrap();
    assert_eq!(allowed["detail"]["added_lines"], 1);
    assert_eq!(allowed["detail"]["removed_lines"], 1);
    assert!(
        allowed["detail"]["unified_diff"]
            .as_str()
            .unwrap()
            .contains("@@")
    );
    let secret = changes.iter().find(|c| c["path"] == "secret.key").unwrap();
    assert_eq!(secret["detail"]["available"], false);
    assert!(
        !String::from_utf8(output.stdout)
            .unwrap()
            .contains("new-secret")
    );
}

#[test]
fn legacy_baseline_diff_is_explicitly_unavailable() {
    let d = TempDir::new().unwrap();
    fs::write(d.path().join("a"), "old").unwrap();
    assert_eq!(code(&run(&d, &["start"])), 0);
    fs::write(d.path().join("a"), "new").unwrap();
    let out = run(&d, &["check", "--diff", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["changes"][0]["detail"]["available"], false);
    assert!(json["changes"][0]["detail"]["added_lines"].is_null());
}

#[test]
fn capture_limits_and_content_integrity_are_enforced() {
    let d = TempDir::new().unwrap();
    fs::write(d.path().join("a"), "12345").unwrap();
    fs::write(d.path().join("b"), "12345").unwrap();
    assert_eq!(
        code(&run(
            &d,
            &[
                "start",
                "--capture-content",
                "--max-file-bytes",
                "5",
                "--max-total-bytes",
                "5"
            ]
        )),
        0
    );
    let path = d.path().join(".scopediff/baseline.json");
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["capture"]["files"][0]["content"], "12345");
    assert!(json["capture"]["files"][1]["content"].is_null());
    json["capture"]["files"][0]["content"] = "wrong".into();
    fs::write(path, serde_json::to_vec(&json).unwrap()).unwrap();
    assert_eq!(code(&run(&d, &["check"])), 1);
}

#[test]
fn detailed_add_delete_unicode_and_missing_newline() {
    let d = TempDir::new().unwrap();
    fs::write(d.path().join("deleted.txt"), "héllo\nlast").unwrap();
    assert_eq!(code(&run(&d, &["start", "--capture-content"])), 0);
    fs::remove_file(d.path().join("deleted.txt")).unwrap();
    fs::write(d.path().join("added.txt"), "added\r\n").unwrap();
    let output = run(&d, &["check", "--diff", "--json"]);
    assert_eq!(code(&output), 3);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let changes = json["changes"].as_array().unwrap();
    let deleted = changes.iter().find(|c| c["path"] == "deleted.txt").unwrap();
    assert_eq!(deleted["detail"]["removed_lines"], 2);
    assert!(
        deleted["detail"]["unified_diff"]
            .as_str()
            .unwrap()
            .contains("No newline at end of file")
    );
    let added = changes.iter().find(|c| c["path"] == "added.txt").unwrap();
    assert_eq!(added["detail"]["added_lines"], 1);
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
fn named_session_directory_symlink_is_rejected() {
    use std::os::unix::fs::symlink;
    let d = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("sentinel"), "preserve").unwrap();
    fs::create_dir(d.path().join(".scopediff")).unwrap();
    symlink(outside.path(), d.path().join(".scopediff/sessions")).unwrap();
    assert_eq!(code(&run(&d, &["start", "--name", "hello"])), 1);
    assert_eq!(code(&run(&d, &["list"])), 1);
    assert_eq!(
        fs::read_to_string(outside.path().join("sentinel")).unwrap(),
        "preserve"
    );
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
