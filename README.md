# ScopeDiff

ScopeDiff is a local-first Rust CLI that records a project baseline and verifies which files changed afterwards. It is useful for checking that an AI-assisted or delegated coding task stayed within its requested file scope.

It detects added, modified, and deleted files using SHA-256 fingerprints. It is a verification aid, not a filesystem protection system, security sandbox, or proof of authorship/correctness.

## Install and use

Build from source with `cargo build --release`, then run the executable from a project root:

```powershell
scopediff start --allow contact.php --allow assets/css/style.css
# make changes
scopediff check
```

Directory scopes include descendants: `scopediff start --allow src/`. A path without a trailing slash is a file unless it already exists as a directory. With no `--allow`, all detected changes are out of scope. Use `scopediff check --json` for machine-readable output.

Commands: `start [--allow PATH]...`, `check [--json]`, `status`, and `reset --yes`. Exit codes are 0 (verified), 1 (operational error), 2 (invalid CLI syntax, produced by Clap), and 3 (out-of-scope change).

When no baseline exists, `status`, `check`, and confirmed `reset` return exit code 1 with instructions to start a session. A corrupt or unsafe baseline is reported separately.

For an AI-assisted task, start a baseline with the files or directories you intend the agent to change, then run `scopediff check` after the task. ScopeDiff reports changes but cannot prevent them or establish code correctness. `status` shows the active baseline; `reset --yes` ends the session. The JSON option emits a JSON object on stdout and diagnostics on stderr.

Install Rust and Cargo, clone the repository, and run `cargo build --release --locked`. The executable is in `target/release` (`scopediff.exe` on Windows). Downloadable packages and crates.io installation are not yet available. See [RELEASE.md](RELEASE.md) for the planned manual release process.

## Scanning, privacy, and limits

ScopeDiff honors `.gitignore` and excludes `.git`, `.scopediff`, `target`, `node_modules`, `.venv`, `__pycache__`, `.env`, and `.env.*`. It does not follow symbolic links. It stores only relative paths, SHA-256 hashes, configuration, and metadata in `.scopediff/baseline.json`; it makes no network requests and stores no file content.

Files unreadable during scanning cause an error rather than being reported unchanged. Like all file scanners, ScopeDiff can observe a filesystem race if files change while scanning; run it when the tree is stable. It does not detect changes to excluded or ignored files.

The project and its metadata directory must be trusted against concurrent modification. Link checks are path-based and cannot prevent an attacker replacing paths between validation and use. The scanner ignores symlinks and Windows reparse points; a scan is not a filesystem transaction. Baseline creation uses a same-directory temporary file and no-clobber persistence, subject to filesystem support. An abrupt termination can leave a temporary file. Reset removes only `baseline.json` and preserves legacy `session.txt`.

Windows is locally tested; CI is configured for Windows, Linux, and macOS, but those CI results must be verified independently. Path comparisons are case-sensitive strings and non-Unicode paths are unsupported. Rename is reported as deletion plus addition. ScopeDiff does not guarantee detection of all changes made during a scan.

## Architecture and contributing

The CLI creates a validated snapshot, scans and hashes the current tree, then performs a deterministic path/hash comparison and applies exact file or directory-boundary scope rules. Run `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, and `cargo test --all-targets` before contributing. See [DEVELOPMENT.md](DEVELOPMENT.md), [CONTRIBUTING.md](CONTRIBUTING.md), and [SECURITY.md](SECURITY.md).

Licensed under [MIT](LICENSE).
