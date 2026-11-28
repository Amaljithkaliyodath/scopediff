use ignore::WalkBuilder;
use std::io;
use std::path::{Path, PathBuf};
/// Uses `.gitignore`; excludes `.git`, `.scopediff`, build/cache directories,
/// symlinks/junctions, and `.env`/`.env.*` files to avoid hashing secrets.
pub fn scan(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .follow_links(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|e| !excluded(e.path(), Some(e.file_name())) && !is_reparse(e.path()))
        .build();
    for entry in walker {
        let entry = entry.map_err(io::Error::other)?;
        let kind = entry
            .file_type()
            .ok_or_else(|| io::Error::other("cannot determine file type"))?;
        if kind.is_symlink() || !kind.is_file() {
            continue;
        }
        if entry.path().to_str().is_none() {
            return Err(io::Error::other("non-Unicode path is not supported"));
        }
        files.push(
            entry
                .path()
                .strip_prefix(root)
                .map_err(io::Error::other)?
                .to_path_buf(),
        );
    }
    files.sort_by_key(|path| path_to_string(path));
    Ok(files)
}
#[cfg(windows)]
fn is_reparse(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_attributes() & 0x400 != 0)
}
#[cfg(not(windows))]
fn is_reparse(_path: &Path) -> bool {
    false
}
fn excluded(path: &Path, name: Option<&std::ffi::OsStr>) -> bool {
    let name = name.and_then(|n| n.to_str()).unwrap_or_default();
    matches!(
        name,
        ".git" | ".scopediff" | "target" | "node_modules" | ".venv" | "__pycache__"
    ) || (path.is_file() && (name == ".env" || name.starts_with(".env.")))
}
pub fn path_to_string(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;
    #[test]
    fn excludes_metadata_and_env() {
        let d = tempdir().unwrap();
        fs::write(d.path().join("keep.txt"), "x").unwrap();
        fs::create_dir(d.path().join("target")).unwrap();
        fs::write(d.path().join("target/out"), "x").unwrap();
        fs::write(d.path().join(".env"), "x").unwrap();
        assert_eq!(scan(d.path()).unwrap(), vec![PathBuf::from("keep.txt")]);
    }
    #[test]
    fn respects_gitignore() {
        let d = tempdir().unwrap();
        fs::create_dir(d.path().join(".git")).unwrap();
        fs::write(d.path().join(".gitignore"), "ignored.txt\n").unwrap();
        fs::write(d.path().join("ignored.txt"), "x").unwrap();
        assert!(
            !scan(d.path())
                .unwrap()
                .contains(&PathBuf::from("ignored.txt"))
        );
    }
}
