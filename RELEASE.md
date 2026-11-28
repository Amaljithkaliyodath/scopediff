# Manual release process

After reviewing and merging the changes, open GitHub Actions, select “Release build artifacts”, choose the intended reviewed revision, and run the workflow manually. Review every job and download the artifacts. Verify their SHA-256 checksums and test the executables on their intended platforms. The workflow creates artifacts only; it does not publish a release.

When satisfied, use GitHub's web interface to create the intended version tag and release, upload the verified archives and checksum files, and publish the release notes. Verify the workflow run for the revision being released.

The workflow packages both `scopediff` and `scopediff-mcp`; keep them together because the MCP server launches the sibling CLI. To build the local VS Code package, run `npm ci --ignore-scripts`, `npm test`, and `npm run package` in `extensions/vscode`. Review and distribute the VSIX manually. Cross-platform CI and human review are required before publishing the 1.0.0 release candidate.
