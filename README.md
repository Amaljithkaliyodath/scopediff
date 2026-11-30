# ScopeDiff

[![Release](https://img.shields.io/github/v/release/Amaljithkaliyodath/scopediff)](https://github.com/Amaljithkaliyodath/scopediff/releases/tag/v1.0.0)
[![crates.io](https://img.shields.io/crates/v/scopediff.svg)](https://crates.io/crates/scopediff)
[![CI](https://github.com/Amaljithkaliyodath/scopediff/actions/workflows/ci.yml/badge.svg)](https://github.com/Amaljithkaliyodath/scopediff/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![VS Code Marketplace](https://img.shields.io/visual-studio-marketplace/v/amalkali.scopediff)](https://marketplace.visualstudio.com/items?itemName=amalkali.scopediff)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-yellow?logo=buymeacoffee)](https://buymeacoffee.com/amaljithkab)

ScopeDiff is a local-first CLI that compares a project with a saved baseline and reports changes outside an allowed file scope. It helps review work performed by AI coding agents or other contributors; it detects changes but does not prevent them.

## Features

- Detect added, modified and deleted files and classify them against allowed paths.
- Show optional line differences when content capture is enabled.
- Manage named sessions and local verification history.
- Include supplemental read-only Git context.
- Use a VS Code sidebar, a local MCP server, or Git hooks and CI workflows.

## Installation

### Cargo

With Rust and Cargo installed, install the [crates.io package](https://crates.io/crates/scopediff):

```sh
cargo install scopediff --locked
```

To install version 1.0.0 specifically:

```sh
cargo install scopediff --version 1.0.0 --locked
```

Cargo installs both `scopediff` and `scopediff-mcp` into its binary directory, which must be on PATH. Verify the CLI with `scopediff --version` and locate the MCP executable with `command -v scopediff-mcp` on Linux or macOS, or `Get-Command scopediff-mcp` in PowerShell.

### Prebuilt binaries

Download the archive and matching `.sha256` file for your platform from the [v1.0.0 release](https://github.com/Amaljithkaliyodath/scopediff/releases/tag/v1.0.0):

| Platform | Archive | Checksum |
| --- | --- | --- |
| Windows x64 | [ZIP](https://github.com/Amaljithkaliyodath/scopediff/releases/download/v1.0.0/scopediff-x86_64-pc-windows-msvc.zip) | [SHA-256](https://github.com/Amaljithkaliyodath/scopediff/releases/download/v1.0.0/scopediff-x86_64-pc-windows-msvc.sha256) |
| Linux x64 | [tar.gz](https://github.com/Amaljithkaliyodath/scopediff/releases/download/v1.0.0/scopediff-x86_64-unknown-linux-gnu.tar.gz) | [SHA-256](https://github.com/Amaljithkaliyodath/scopediff/releases/download/v1.0.0/scopediff-x86_64-unknown-linux-gnu.sha256) |
| macOS Apple Silicon | [tar.gz](https://github.com/Amaljithkaliyodath/scopediff/releases/download/v1.0.0/scopediff-aarch64-apple-darwin.tar.gz) | [SHA-256](https://github.com/Amaljithkaliyodath/scopediff/releases/download/v1.0.0/scopediff-aarch64-apple-darwin.sha256) |
| macOS Intel | [tar.gz](https://github.com/Amaljithkaliyodath/scopediff/releases/download/v1.0.0/scopediff-x86_64-apple-darwin.tar.gz) | [SHA-256](https://github.com/Amaljithkaliyodath/scopediff/releases/download/v1.0.0/scopediff-x86_64-apple-darwin.sha256) |

Compare the downloaded archive's SHA-256 with its checksum file before extracting. For example, on Windows use `Get-FileHash .\scopediff-x86_64-pc-windows-msvc.zip -Algorithm SHA256`; on Linux use `sha256sum <archive>` and on macOS use `shasum -a 256 <archive>`. A checksum checks integrity, not publisher identity.

Extract the ZIP with File Explorer or `Expand-Archive`; extract a Unix archive with `tar -xzf <archive>`. Add the extracted directory to your PATH, or invoke the executable by its full path. Keep `scopediff` and `scopediff-mcp` together if using MCP. On Unix, use `chmod +x scopediff scopediff-mcp` if necessary. Verify the CLI with `scopediff --version`.

## Quick start

From your project root, start a baseline before the task and allow the intended directory:

```sh
scopediff start --allow src/
# Make the intended changes, or ask an agent to do so.
scopediff check
```

The check lists changes and their scope. Verification passes when no detected changes are outside the allowed paths. Exit code 0 indicates a passing check, 3 an out-of-scope change, 1 an operational error, and 2 invalid command syntax. When finished, remove the baseline with `scopediff reset --yes`.

## CLI reference

Run commands in the project root. Omit `--name` to use the default session.

| Command | Purpose and useful options |
| --- | --- |
| `start` | Create a baseline: repeat `--allow PATH`; use `--name NAME`, `--git`, or `--capture-content`. Capture limits can be set with `--max-file-bytes` and `--max-total-bytes`. Without `--allow`, every detected change is out of scope. |
| `check` | Verify changes; accepts `--name`, `--json`, `--diff` and `--git`. |
| `status` | Show baseline configuration; accepts `--name` and `--git`. |
| `list` | List sessions; accepts `--json`. |
| `history` | Show history; accepts `--name`, `--limit` and `--json`. Use `--clear --yes` to clear history. |
| `reset` | Remove a baseline; accepts `--name` and requires `--yes`. |

For example:

```sh
scopediff start --name task --allow src/ --capture-content --git
scopediff check --name task --diff --git
scopediff history --name task --limit 20
scopediff reset --name task --yes
```

Detailed differences require a content-capturing baseline and may be unavailable for excluded, binary or oversized content. Git information is supplemental; it does not change ScopeDiff's scope verdict. Use `scopediff <command> --help` for all options.

## VS Code

Install [ScopeDiff from the Marketplace](https://marketplace.visualstudio.com/items?itemName=amalkali.scopediff), or run `code --install-extension amalkali.scopediff`. Install the CLI separately and ensure it is on PATH; alternatively set `scopediff.executable` to its trusted executable path in VS Code settings. A trusted local workspace is required.

Open the ScopeDiff sidebar, start a session with the intended paths, then select it to check changes. The Command Palette also provides **Refresh Sessions**, **Start Session**, **Check Session**, **View History**, **Reset Session**, and **Check Version**, each prefixed with `ScopeDiff:`. See the [extension guide](extensions/vscode/README.md).

## MCP and automation

The local MCP server exposes session operations over stdio to a trusted MCP client. Start it with `scopediff-mcp --workspace /absolute/path/to/project`; it requires the CLI alongside the server executable. Diff access and reset are disabled unless explicitly enabled. See [MCP.md](MCP.md) for tools, permissions, client configuration examples and limitations.

Run checks from a pre-commit hook or CI job after creating a baseline in the same workspace. See [AUTOMATION.md](AUTOMATION.md) for examples and baseline handling.

## Security and limitations

ScopeDiff is a local verification aid, not a sandbox or tamper-proof audit system. It cannot prevent changes or prove correctness or authorship. Ignored and excluded files are not scanned, and concurrent filesystem changes can affect results. Trust the workspace, configured CLI and Git executable; the local MCP server does not authenticate clients.

Add `.scopediff/` to your project's `.gitignore` or local Git exclude file; ScopeDiff does not do this automatically, and ignore rules do not protect already tracked files. Optional content snapshots are unencrypted and may contain confidential source code. Release binaries are unsigned; review the release source and checksums before use.

Windows was tested locally and CI covers Windows, Linux and macOS; platform-specific behavior and client configurations require validation in your environment. A prior Rust dependency audit flagged the transitive `chrono` dependency as unmaintained (RUSTSEC-2026-0543); check current audit results. See the [security policy](SECURITY.md) for details.

## Development and license

With Rust and Cargo installed, run `cargo build --release --locked`, `cargo test --locked`, and `cargo clippy --all-targets --locked -- -D warnings`. See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidance. ScopeDiff is licensed under the [MIT License](LICENSE).

## Support ScopeDiff

ScopeDiff is free and open source. Financial support is entirely optional; you can [buy the maintainer a coffee](https://buymeacoffee.com/amaljithkab) if you wish. Contributions, feedback and GitHub stars are also welcome.
