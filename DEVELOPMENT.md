# Development notes

`main.rs` parses the Clap CLI and maps results to documented exit codes. `scanner.rs` discovers safe, non-ignored files. `hasher.rs` streams SHA-256 in 8192-byte chunks. `snapshot.rs` validates and atomically persists metadata. `scope.rs` normalizes allowed relative paths and enforces directory boundaries. `diff.rs` compares hash maps, and `report.rs` renders text or JSON. `session.rs` owns start/status/reset.

Rust's `Result<T, E>` carries either a value or an error; `?` returns an error early, keeping I/O code readable. `struct` groups named fields, `enum` represents one of several variants, and `derive` asks Rust libraries to generate traits such as JSON serialization. `Path`/`PathBuf` avoid assuming slash styles.

Dependencies: Clap parses strict CLI syntax; ignore applies gitignore-aware traversal; Serde and serde_json serialize snapshots; sha2 supplies SHA-256; tempfile isolates tests. Tests create temporary directories, test hashing boundaries, scanner exclusions, persistence validation, diffs, and scope boundaries. The runtime flow is: parse command → validate scope → scan/hash baseline or current files → compare → classify scope → print report.

`content.rs` manages capture limits, filename exclusions and hash verification. `similar` produces line diffs for bounded inputs; its MIT license is compatible with the project. Schema 2 embeds capture records in the atomically persisted baseline, while schema 1 remains hash-only.

`session_name.rs` validates portable names; `storage.rs` coordinates named baselines and quotas using an OS file lock; `history.rs` validates and atomically replaces a bounded JSON history. Locks coordinate cooperating processes only.

`git.rs` runs bounded read-only Git queries; `scopediff-mcp` uses the Apache-2.0-compatible rmcp SDK and Tokio for a local stdio server. The VS Code extension invokes the same CLI rather than duplicating verification. Run `npm ci --ignore-scripts` and `npm test` in `extensions/vscode` to validate it.

Install a Rust toolchain with Cargo and the rustfmt and Clippy components. Run `cargo build`, `cargo test --all-targets --locked`, `cargo fmt --all -- --check`, and `cargo clippy --all-targets --locked -- -D warnings`. Integration tests run the CLI in temporary directories. Use `cargo run -- --help` for local debugging. CI runs these checks and a release build on three operating systems; inspect actual CI results before release. Review the diff and release notes, then the maintainer handles commits, tags and publication manually.
