# Development notes

`main.rs` parses the Clap CLI and maps results to documented exit codes. `scanner.rs` discovers safe, non-ignored files. `hasher.rs` streams SHA-256 in 8192-byte chunks. `snapshot.rs` validates and atomically persists metadata. `scope.rs` normalizes allowed relative paths and enforces directory boundaries. `diff.rs` compares hash maps, and `report.rs` renders text or JSON. `session.rs` owns start/status/reset.

Rust's `Result<T, E>` carries either a value or an error; `?` returns an error early, keeping I/O code readable. `struct` groups named fields, `enum` represents one of several variants, and `derive` asks Rust libraries to generate traits such as JSON serialization. `Path`/`PathBuf` avoid assuming slash styles.

Dependencies: Clap parses strict CLI syntax; ignore applies gitignore-aware traversal; Serde and serde_json serialize snapshots; sha2 supplies SHA-256; tempfile isolates tests. Tests create temporary directories, test hashing boundaries, scanner exclusions, persistence validation, diffs, and scope boundaries. The runtime flow is: parse command → validate scope → scan/hash baseline or current files → compare → classify scope → print report.
