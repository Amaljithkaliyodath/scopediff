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
        .filter_entry(|e| !excluded(e.path(), Some(e.file_name())))
        .build();
    for entry in walker {
        let entry = entry.map_err(io::Error::other)?;
        if entry.file_type().is_some_and(|kind| kind.is_symlink()) || !entry.path().is_file() {
            continue;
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
}
