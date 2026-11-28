# Contributing

Open an issue describing the proposed change, keep pull requests focused, and include tests for behavioral changes. Before opening a pull request run formatting, Clippy with warnings denied, tests, and a release build.

Report bugs with reproduction steps, operating system, expected behavior, and actual output; remove sensitive information. Propose larger features in an issue first. Develop on a focused feature branch, use descriptive commit messages, and explain behavior changes and validation in the pull request. Update documentation when behavior changes. Run `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, and `cargo test --all-targets --locked` before submitting.
