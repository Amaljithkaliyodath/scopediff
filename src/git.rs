//! Read-only, bounded Git subprocess execution.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitContext {
    pub repository_root: String,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub state: String,
}

#[derive(Debug, Serialize)]
pub struct GitEntry {
    pub path: String,
    pub original_path: Option<String>,
    pub index_status: Option<String>,
    pub worktree_status: Option<String>,
    pub staged: bool,
    pub unstaged: bool,
    pub untracked: bool,
    pub conflicted: bool,
}

#[derive(Debug, Serialize)]
pub struct GitReport {
    pub current: GitContext,
    pub starting: Option<GitContext>,
    pub branch_changed: Option<bool>,
    pub state_changed: Option<bool>,
    pub head_changed: Option<bool>,
    pub staged: usize,
    pub unstaged: usize,
    pub untracked: usize,
    pub conflicted: usize,
    pub truncated: bool,
    pub entries: Vec<GitEntry>,
}

const MAX_STDOUT: usize = 8 * 1024 * 1024;
const MAX_STDERR: usize = 64 * 1024;
const COMMAND_LIMIT: Duration = Duration::from_secs(10);

/// Run a fixed read-only Git query. Git itself and PATH are part of the local trust boundary.
fn query(root: &Path, args: &[&str], deadline: Instant) -> Result<Vec<u8>> {
    if Instant::now() >= deadline {
        return Err("Git query timed out".into());
    }
    let mut command = Command::new("git");
    command
        .current_dir(root)
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.untrackedCache=false",
            "-c",
            "core.pager=cat",
        ])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            command.env_remove(key);
        }
    }
    // Set these after removing inherited GIT_* overrides.
    command
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_PAGER", "cat")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        );
    run_command(command, deadline)
}

fn run_command(mut command: Command, deadline: Instant) -> Result<Vec<u8>> {
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot run Git: {e}"))?;
    let stdout = child.stdout.take().ok_or("Git stdout unavailable")?;
    let stderr = child.stderr.take().ok_or("Git stderr unavailable")?;
    let (tx, rx) = mpsc::channel();
    for (kind, mut stream, limit) in [
        (0, Box::new(stdout) as Box<dyn Read + Send>, MAX_STDOUT),
        (1, Box::new(stderr) as Box<dyn Read + Send>, MAX_STDERR),
    ] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let result = read_bounded(&mut stream, limit);
            let _ = tx.send((kind, result));
        });
    }
    drop(tx);
    let limit = deadline.min(Instant::now() + COMMAND_LIMIT);
    let mut result: [Option<Vec<u8>>; 2] = [None, None];
    let mut status = None;
    loop {
        while let Ok((kind, data)) = rx.try_recv() {
            match data {
                Ok(bytes) if bytes.len() <= if kind == 0 { MAX_STDOUT } else { MAX_STDERR } => {
                    result[kind] = Some(bytes)
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Git output exceeded its limit or could not be read".into());
                }
            }
        }
        if status.is_none() {
            status = child.try_wait()?;
        }
        if let Some(exit) = status
            && let (Some(out), Some(err)) = (&result[0], &result[1])
        {
            if !exit.success() {
                return Err(format!(
                    "Git query failed: {}",
                    escape(&String::from_utf8_lossy(err))
                )
                .into());
            }
            return Ok(out.clone());
        }
        if Instant::now() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Git query timed out".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn read_bounded(stream: &mut dyn Read, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    stream.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn escape(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_control() {
                c.escape_default().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}

/// Discover the Git working tree root without modifying the repository.
pub fn repository_root(root: &Path) -> Result<String> {
    let bytes = query(
        root,
        &["rev-parse", "--show-toplevel"],
        Instant::now() + Duration::from_secs(30),
    )?;
    let value = std::str::from_utf8(&bytes)
        .map_err(|_| "Git returned a non-UTF-8 repository path")?
        .trim_end_matches(['\r', '\n']);
    if value.is_empty() {
        return Err("Git returned an empty repository path".into());
    }
    Ok(value.to_owned())
}

pub fn collect(root: &Path, starting: Option<&GitContext>) -> Result<GitReport> {
    let deadline = Instant::now() + Duration::from_secs(30);
    let repo_bytes = query(root, &["rev-parse", "--show-toplevel"], deadline)?;
    let repo = std::str::from_utf8(&repo_bytes)?.trim_end_matches(['\r', '\n']);
    let repository = Path::new(repo).canonicalize()?;
    let project = root.canonicalize()?;
    let prefix = project
        .strip_prefix(&repository)
        .map_err(|_| "project is outside Git working tree")?;
    let output = query(
        root,
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ],
        deadline,
    )?;
    if output.last() != Some(&0) {
        return Err("malformed Git status: missing NUL terminator".into());
    }
    let mut saw_head = false;
    let mut saw_oid = false;
    let mut branch = None;
    let mut head = None;
    let mut state = "normal".to_owned();
    let mut entries = Vec::new();
    let mut records = output.split(|b| *b == 0).filter(|s| !s.is_empty());
    while let Some(record) = records.next() {
        let text =
            std::str::from_utf8(record).map_err(|_| "Git status contains a non-UTF-8 path")?;
        if let Some(oid) = text.strip_prefix("# branch.oid ") {
            if saw_oid {
                return Err("malformed Git status: duplicate branch oid".into());
            }
            saw_oid = true;
            if oid == "(initial)" {
                state = "unborn".into();
            } else {
                if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("malformed Git branch oid".into());
                }
                head = Some(oid.to_owned());
            }
            continue;
        }
        if let Some(value) = text.strip_prefix("# branch.head ") {
            if saw_head || value.is_empty() {
                return Err("malformed Git branch head".into());
            }
            saw_head = true;
            if value == "(detached)" {
                state = "detached".into();
            } else {
                branch = Some(value.to_owned());
            }
            continue;
        }
        if text.starts_with('#') || text.starts_with("! ") {
            continue;
        }
        let (path, xy, untracked, conflicted, rename) = if let Some(path) = text.strip_prefix("? ")
        {
            (path, "..", true, false, false)
        } else if text.starts_with("1 ") {
            let fields: Vec<_> = text.splitn(9, ' ').collect();
            if fields.len() != 9 {
                return Err("malformed Git status record".into());
            }
            (fields[8], fields[1], false, false, false)
        } else if text.starts_with("2 ") {
            let fields: Vec<_> = text.splitn(10, ' ').collect();
            if fields.len() != 10 {
                return Err("malformed Git rename record".into());
            }
            (fields[9], fields[1], false, false, true)
        } else if text.starts_with("u ") {
            let fields: Vec<_> = text.splitn(11, ' ').collect();
            if fields.len() != 11 {
                return Err("malformed Git conflict record".into());
            }
            (fields[10], fields[1], false, true, false)
        } else {
            return Err("unsupported Git status record".into());
        };
        let source = if rename {
            let bytes = records.next().ok_or("missing Git rename source")?;
            let source =
                std::str::from_utf8(bytes).map_err(|_| "Git rename source is not UTF-8")?;
            Path::new(source)
                .strip_prefix(prefix)
                .ok()
                .and_then(|p| p.to_str())
                .map(|s| s.replace('\\', "/"))
                .filter(|p| {
                    !crate::content::sensitive(p)
                        && !p.split('/').any(|s| {
                            matches!(
                                s,
                                ".git"
                                    | ".scopediff"
                                    | "target"
                                    | "node_modules"
                                    | ".venv"
                                    | "__pycache__"
                            )
                        })
                })
        } else {
            None
        };
        let path = Path::new(path);
        let relative = match path.strip_prefix(prefix) {
            Ok(path) => path
                .to_str()
                .ok_or("Git path is not UTF-8")?
                .replace('\\', "/"),
            Err(_) => match source.as_ref() {
                Some(path) => path.clone(),
                None => continue,
            },
        };
        if !crate::scope::valid_stored_path(&relative) {
            return Err("unsafe Git status path".into());
        }
        if crate::content::sensitive(&relative)
            || relative.split('/').any(|s| {
                matches!(
                    s,
                    ".git" | ".scopediff" | "target" | "node_modules" | ".venv" | "__pycache__"
                )
            })
        {
            continue;
        }
        let codes = xy.as_bytes();
        if codes.len() != 2 || !codes.iter().all(|b| b".MADRCUT?!".contains(b)) {
            return Err("malformed Git status flags".into());
        }
        if entries.len() >= 10_000 {
            return Err("Git status exceeds 10,000 paths".into());
        }
        entries.push(GitEntry {
            path: relative,
            original_path: source,
            index_status: if untracked {
                None
            } else {
                Some((codes[0] as char).to_string())
            },
            worktree_status: if untracked {
                None
            } else {
                Some((codes[1] as char).to_string())
            },
            staged: !untracked && codes[0] != b'.',
            unstaged: !untracked && codes[1] != b'.',
            untracked,
            conflicted,
        });
    }
    if !saw_head || !saw_oid {
        return Err("Git status is missing branch context".into());
    }
    let current = GitContext {
        repository_root: repository.to_string_lossy().into_owned(),
        branch,
        head,
        state,
    };
    if let Some(old) = starting
        && old.repository_root != current.repository_root
    {
        return Err("Git repository changed since baseline".into());
    }
    let branch_changed = starting.map(|old| old.branch != current.branch);
    let state_changed = starting.map(|old| old.state != current.state);
    let head_changed = starting.map(|old| old.head != current.head);
    let mut report = GitReport {
        current,
        starting: starting.cloned(),
        branch_changed,
        state_changed,
        head_changed,
        staged: 0,
        unstaged: 0,
        untracked: 0,
        conflicted: 0,
        truncated: false,
        entries,
    };
    for entry in &report.entries {
        report.staged += usize::from(entry.staged);
        report.unstaged += usize::from(entry.unstaged);
        report.untracked += usize::from(entry.untracked);
        report.conflicted += usize::from(entry.conflicted);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn non_repository_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(repository_root(dir.path()).is_err());
    }
    #[test]
    fn controls_are_escaped() {
        assert!(!escape("x\x1b\n").contains('\x1b'));
    }
    #[test]
    fn bounded_reader_and_expired_deadline() {
        let mut data = std::io::Cursor::new(vec![1u8; 40]);
        assert_eq!(read_bounded(&mut data, 10).unwrap().len(), 11);
        let dir = tempfile::tempdir().unwrap();
        assert!(
            query(
                dir.path(),
                &["--version"],
                Instant::now() - Duration::from_secs(1)
            )
            .unwrap_err()
            .to_string()
            .contains("timed out")
        );
    }
    #[test]
    fn child_fixture() {
        match std::env::var("SCOPEDIFF_TEST_CHILD").as_deref() {
            Ok("sleep") => std::thread::sleep(Duration::from_secs(5)),
            Ok("flood") => {
                use std::io::Write;
                let block = vec![b'x'; 65536];
                let mut out = std::io::stdout().lock();
                for _ in 0..130 {
                    if out.write_all(&block).is_err() {
                        break;
                    }
                }
            }
            _ => (),
        }
    }
    #[test]
    fn subprocess_timeout_and_output_limit_are_enforced() {
        for (mode, expected) in [("sleep", "timed out"), ("flood", "limit")] {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args(["--exact", "git::tests::child_fixture", "--nocapture"])
                .env("SCOPEDIFF_TEST_CHILD", mode)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let deadline =
                Instant::now() + Duration::from_secs(if mode == "sleep" { 1 } else { 10 });
            assert!(
                run_command(command, deadline)
                    .unwrap_err()
                    .to_string()
                    .contains(expected)
            );
        }
    }
}
