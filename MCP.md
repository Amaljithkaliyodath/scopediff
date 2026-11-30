# Local MCP server

Build both executables with `cargo build --release --locked`. Start `scopediff-mcp --workspace /absolute/trusted/project`; it uses the `scopediff` executable alongside the server binary. The server uses MCP stdio, limits incoming messages to 1 MiB and bounds child output. It exposes session start, check, status, list, history, diff, and reset tools. Source diffs and text capture are disabled unless `--allow-diffs` is supplied. Reset requires both `--allow-reset` at server start and `confirm: true` in the tool call.

The 1 MiB limit includes the terminating newline. The transport discards an oversized line without responding to that request, then accepts subsequent messages; clients should apply a request timeout. An unfinished line may keep the connection waiting until more input or EOF, but its buffered data remains bounded.

The available tools are `start_session`, `check_scope`, `get_session_status`, `list_sessions`, `get_history`, `get_diff`, and `reset_session`. The server is fixed to the workspace supplied at startup. Allowed paths passed to `start_session` must be relative to that workspace.

The server must be started only for a trusted local workspace and rejects paths outside it. Sensitive-filename changes are omitted from tool response entries and counted in `redacted_sensitive_changes`; verification totals remain unchanged. Filename filtering is not a guarantee against secrets in ordinary source files. It does not authenticate the client: anyone able to connect to its stdio process has the enabled tool permissions. File-system race limitations described in SECURITY.md still apply. The server does not require an AI API key or network service.

The following configuration examples are illustrative and have not been verified with specific client versions. Replace paths with local absolute paths.

Codex (`config.toml`):

```toml
[mcp_servers.scopediff]
command = "/absolute/path/to/scopediff-mcp"
args = ["--workspace", "/absolute/path/to/project"]
```

Claude Code (`.mcp.json`):

```json
{"mcpServers":{"scopediff":{"command":"/absolute/path/to/scopediff-mcp","args":["--workspace","/absolute/path/to/project"]}}}
```

If the client cannot start the server, check that both executables are together, executable, and that the workspace path exists. If a tool is denied, check the server's startup permissions and the tool arguments; enabling `--allow-diffs` permits source disclosure and `--allow-reset` permits confirmed baseline removal. Client-specific setup and compatibility should be verified with the client's documentation.
