# Manual release process

After reviewing and merging the changes, open GitHub Actions, select “Release build artifacts”, choose the intended reviewed revision, and run the workflow manually. Review every job and download the artifacts. Verify their SHA-256 checksums and test the executables on their intended platforms. The workflow creates artifacts only; it does not publish a release.

When satisfied, use GitHub's web interface to create the intended version tag and release, upload the verified archives and checksum files, and publish the release notes. Verify the workflow run for the revision being released.
