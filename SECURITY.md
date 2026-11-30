# Security policy

Please report potential vulnerabilities privately to the repository maintainer rather than opening a public issue. ScopeDiff is not a sandbox or tamper-proof audit system; do not rely on it as a security control.

Contact the maintainer through an available private repository reporting channel if one is enabled; do not post sensitive details publicly. No particular response time is guaranteed.

The project directory and metadata are assumed not to be modified by a hostile concurrent process. Link checks reduce accidental redirection but are not atomic with subsequent filesystem operations. File contents can change during scanning, and exclusions mean some changes are not observed.

Baseline files with multiple hard links are rejected on Windows and Unix. Creating a baseline uses no-clobber persistence; reset removes a directory entry rather than writing file contents. Filesystem link checks are not a defense against hostile concurrent replacement.

Opt-in content capture stores source text in the local baseline. Filename filtering reduces accidental exposure but does not identify every secret. Protect the project directory and its metadata with appropriate filesystem permissions; Windows ACLs depend on the containing directory.

ScopeDiff does not add Git ignore rules. Add `.scopediff/` to `.gitignore` or a local exclude file and review already tracked files separately; Git ignore rules do not hide tracked files. Release binaries are unsigned, and checksum verification alone does not authenticate their publisher.

Captured content is not encrypted. Diff computation is bounded by input size, line count and the product of old and new line counts; oversized comparisons are reported unavailable.

Named sessions and history use an OS-backed cooperative lock and bounded storage. Other processes, including older ScopeDiff versions, do not respect that lock; hostile concurrent filesystem replacement remains outside the trust boundary. History stores counts and timestamps, not file paths or contents.

Git integration runs fixed read-only commands and disables optional Git locks, lazy fetch, prompts and filesystem monitoring. PATH and the Git installation must be trusted; this is not protection against hostile local executables or concurrent processes. The MCP server is local and unauthenticated, so only launch it with trusted clients and workspace paths; diff and reset capabilities are disabled unless explicitly enabled.

Git output and subprocess time are bounded, and the process is terminated on timeout or output overflow. A hostile Git executable or descendant process may evade process-tree cleanup. Git's local repository configuration and filesystem remain part of the trust boundary. Extension commands require VS Code Workspace Trust and execute only the configured CLI path; trust that executable before enabling them.
