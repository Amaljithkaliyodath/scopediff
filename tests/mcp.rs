use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

#[test]
fn bounded_lines_and_malformed_messages_allow_subsequent_requests() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_scopediff-mcp"))
        .args(["--workspace", dir.path().to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| -> Result<(), String> {
            let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
            writeln!(input, "{init}").map_err(|e| e.to_string())?;
            let mut line = String::new();
            output.read_line(&mut line).map_err(|e| e.to_string())?;
            let message: serde_json::Value =
                serde_json::from_str(&line).map_err(|e| e.to_string())?;
            if message["id"] != 1 {
                return Err("initialization failed".into());
            }
            let ping = r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;
            writeln!(input, "{ping}{}", " ".repeat(1024 * 1024 - ping.len() - 1))
                .map_err(|e| e.to_string())?;
            line.clear();
            output.read_line(&mut line).map_err(|e| e.to_string())?;
            let message: serde_json::Value =
                serde_json::from_str(&line).map_err(|e| e.to_string())?;
            if message["id"] != 2 {
                return Err("boundary request failed".into());
            }
            writeln!(input, "{}", "x".repeat(1024 * 1024)).map_err(|e| e.to_string())?;
            writeln!(input, "{{invalid json").map_err(|e| e.to_string())?;
            writeln!(
                input,
                "{{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}}"
            )
            .map_err(|e| e.to_string())?;
            for _ in 0..3 {
                line.clear();
                if output.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                    return Err("server closed".into());
                }
                let message: serde_json::Value =
                    serde_json::from_str(&line).map_err(|e| e.to_string())?;
                if message["id"] == 3 {
                    return Ok(());
                }
            }
            Err("subsequent request failed".into())
        })();
        let _ = tx.send(result);
    });
    let result = rx.recv_timeout(std::time::Duration::from_secs(15));
    let _ = child.kill();
    let _ = child.wait();
    result.expect("MCP request timed out").unwrap();
}

#[test]
fn initializes_lists_and_enforces_workspace_authorization() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_scopediff-mcp"))
        .args(["--workspace", dir.path().to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut call = |request: serde_json::Value| -> serde_json::Value {
        writeln!(input, "{request}").unwrap();
        input.flush().unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };
    let init = call(
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
    );
    assert_eq!(init["id"], 1);
    assert!(init["result"]["capabilities"]["tools"].is_object());
    let tools = call(serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}));
    assert!(
        tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "start_session")
    );
    let denied = call(
        serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"start_session","arguments":{"allow":["../escape"]}}}),
    );
    assert_eq!(denied["result"]["isError"], true);
    let start = call(
        serde_json::json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"start_session","arguments":{"name":"test","allow":["safe.txt"]}}}),
    );
    assert_ne!(start["result"]["isError"], true);
    let check = call(
        serde_json::json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"check_scope","arguments":{"name":"test"}}}),
    );
    assert_ne!(check["result"]["isError"], true);
    let history = call(
        serde_json::json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"get_history","arguments":{"name":"test"}}}),
    );
    assert_ne!(history["result"]["isError"], true);
    let denied = call(
        serde_json::json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"reset_session","arguments":{"name":"test","confirm":true}}}),
    );
    assert_eq!(denied["result"]["isError"], true);
    let denied = call(
        serde_json::json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"get_diff","arguments":{"name":"test"}}}),
    );
    assert_eq!(denied["result"]["isError"], true);
    drop(call);
    drop(input);
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn explicitly_enabled_diffs_and_reset_work() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .current_dir(dir.path())
            .args(args)
            .env("GIT_AUTHOR_NAME", "Fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
            .env("GIT_COMMITTER_NAME", "Fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
            .status()
            .unwrap();
        assert!(status.success());
    };
    git(&["init", "-q"]);
    std::fs::write(dir.path().join("a.txt"), "before\n").unwrap();
    git(&["add", "a.txt"]);
    git(&["commit", "-qm", "fixture"]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_scopediff-mcp"))
        .args([
            "--workspace",
            dir.path().to_str().unwrap(),
            "--allow-diffs",
            "--allow-reset",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut call = |request: serde_json::Value| -> serde_json::Value {
        writeln!(input, "{request}").unwrap();
        input.flush().unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };
    call(
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
    );
    let start = call(
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"start_session","arguments":{"name":"task","allow":["a.txt"],"capture_content":true,"git":true}}}),
    );
    assert_ne!(start["result"]["isError"], true);
    std::fs::write(dir.path().join("a.txt"), "after\n").unwrap();
    let check = call(
        serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"check_scope","arguments":{"name":"task","git":true}}}),
    );
    assert_eq!(check["result"]["structuredContent"]["exit_code"], 0);
    std::fs::write(dir.path().join("unauthorized.txt"), "outside\n").unwrap();
    std::fs::write(dir.path().join("secret.key"), "private-token").unwrap();
    let diff = call(
        serde_json::json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"get_diff","arguments":{"name":"task","git":true}}}),
    );
    assert_eq!(diff["result"]["structuredContent"]["exit_code"], 3);
    assert!(diff.to_string().contains("after"));
    assert!(!diff.to_string().contains("secret.key"));
    assert!(!diff.to_string().contains("private-token"));
    let reset = call(
        serde_json::json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"reset_session","arguments":{"name":"task","confirm":true}}}),
    );
    assert_ne!(reset["result"]["isError"], true);
    assert!(!dir.path().join(".scopediff/sessions/task.json").exists());
    drop(call);
    drop(input);
    let _ = child.kill();
    let _ = child.wait();
}
