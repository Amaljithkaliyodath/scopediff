# Security policy

Please report potential vulnerabilities privately to the repository maintainer rather than opening a public issue. ScopeDiff is not a sandbox or tamper-proof audit system; do not rely on it as a security control.

Version 0.1.0 is unreleased. Contact the maintainer through an available private repository reporting channel if one is enabled; do not post sensitive details publicly. No particular response time is guaranteed.

The project directory and metadata are assumed not to be modified by a hostile concurrent process. Link checks reduce accidental redirection but are not atomic with subsequent filesystem operations. File contents can change during scanning, and exclusions mean some changes are not observed.

Baseline files with multiple hard links are rejected on Windows and Unix. Creating a baseline uses no-clobber persistence; reset removes a directory entry rather than writing file contents. Filesystem link checks are not a defense against hostile concurrent replacement.
