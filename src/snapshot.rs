use crate::{Result, hasher, scanner, scope::AllowedPath};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 1;
pub const BASELINE_FILE: &str = "baseline.json";
const MAX_BASELINE_BYTES: u64 = 128 * 1024 * 1024;
const MISSING_SESSION: &str =
    "No active ScopeDiff session.\nRun 'scopediff start --allow <path>' to begin.";

pub fn metadata_dir(root: &Path, create: bool) -> Result<std::path::PathBuf> {
    let dir = root.join(".scopediff");
    if create {
        match fs::create_dir(&dir) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
    }
    let metadata = fs::symlink_metadata(&dir)?;
    if !metadata.is_dir() || is_redirect(&metadata) {
        return Err("unsafe .scopediff metadata directory (link or non-directory)".into());
    }
    Ok(dir)
}

#[cfg(windows)]
fn is_redirect(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    metadata.file_type().is_symlink() || (metadata.file_attributes() & 0x400 != 0)
}

#[cfg(not(windows))]
fn is_redirect(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

pub fn checked_baseline(root: &Path) -> Result<std::path::PathBuf> {
    let dir = metadata_dir(root, false).map_err(|error| {
        if error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            Box::<dyn std::error::Error>::from(MISSING_SESSION)
        } else {
            error
        }
    })?;
    let path = dir.join(BASELINE_FILE);
    let meta = fs::symlink_metadata(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Box::<dyn std::error::Error>::from(MISSING_SESSION)
        } else {
            Box::<dyn std::error::Error>::from(e)
        }
    })?;
    if !meta.is_file() || is_redirect(&meta) {
        return Err("unsafe baseline: expected a regular, non-linked file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err("unsafe baseline: hard links are not supported".into());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let file = File::open(&path)?;
        // The handle is valid while `file` is alive, and the output points to initialized writable storage.
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        if info.nNumberOfLinks != 1 {
            return Err(
                "unsafe baseline: hard links are not supported or link count is unavailable".into(),
            );
        }
    }
    if meta.len() > MAX_BASELINE_BYTES {
        return Err("baseline exceeds size limit".into());
    }
    Ok(path)
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileRecord {
    pub path: String,
    pub hash: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema_version: u32,
    pub project_root: String,
    pub hash_algorithm: String,
    pub created_at_unix_seconds: u64,
    pub file_count: usize,
    pub files: Vec<FileRecord>,
    pub allowed_scopes: Vec<AllowedPath>,
}
impl Snapshot {
    pub fn create(root: &Path, allowed_scopes: Vec<AllowedPath>) -> Result<Self> {
        let mut files = Vec::new();
        for path in scanner::scan(root)? {
            files.push(FileRecord {
                path: scanner::path_to_string(&path),
                hash: hasher::hash_file(&root.join(path))?,
            });
        }
        Ok(Self {
            schema_version: SCHEMA_VERSION,
            project_root: root.canonicalize()?.to_string_lossy().into_owned(),
            hash_algorithm: "sha256".into(),
            created_at_unix_seconds: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
            file_count: files.len(),
            files,
            allowed_scopes,
        })
    }
    pub fn baseline_path(root: &Path) -> std::path::PathBuf {
        root.join(".scopediff").join(BASELINE_FILE)
    }
    pub fn save_new(&self, root: &Path) -> Result<()> {
        self.validate()?;
        let dir = metadata_dir(root, true)?;
        let path = Self::baseline_path(root);
        let data = serde_json::to_vec_pretty(self)?;
        if data.len() as u64 > MAX_BASELINE_BYTES {
            return Err("baseline exceeds size limit".into());
        }
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        file.write_all(&data)?;
        file.write_all(b"\n")?;
        file.as_file().sync_all()?;
        file.persist_noclobber(&path).map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                "An active baseline already exists. Run 'scopediff status' to inspect it or 'scopediff reset --yes' to remove it.".to_string()
            } else { format!("Cannot save baseline at {}: {}", path.display(), e.error) }
        })?;
        Ok(())
    }
    pub fn load(root: &Path) -> Result<Self> {
        let path = checked_baseline(root)?;
        let file = File::open(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Box::<dyn std::error::Error>::from(MISSING_SESSION)
            } else {
                Box::new(e) as Box<dyn std::error::Error>
            }
        })?;
        let snapshot: Self =
            serde_json::from_reader(file).map_err(|e| format!("invalid baseline JSON: {e}"))?;
        snapshot.validate()?;
        if snapshot.project_root != root.canonicalize()?.to_string_lossy() {
            return Err("baseline belongs to a different project root".into());
        }
        Ok(snapshot)
    }
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported baseline schema version {}",
                self.schema_version
            )
            .into());
        }
        if self.hash_algorithm != "sha256" {
            return Err("unsupported baseline hash algorithm".into());
        }
        if self.file_count != self.files.len() {
            return Err("baseline file_count does not match files".into());
        }
        let mut paths = BTreeSet::new();
        for file in &self.files {
            if !crate::scope::valid_stored_path(&file.path)
                || !paths.insert(&file.path)
                || file.hash.len() != 64
                || !file.hash.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("baseline contains an invalid file record".into());
            }
        }
        let mut scopes = BTreeSet::new();
        for scope in &self.allowed_scopes {
            if !crate::scope::valid_stored_path(&scope.path) || !scopes.insert(&scope.path) {
                return Err("baseline contains an invalid or duplicate allowed scope".into());
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;
    #[test]
    fn saves_loads_and_validates() {
        let d = tempdir().unwrap();
        fs::write(d.path().join("a"), "a").unwrap();
        let s = Snapshot::create(d.path(), vec![]).unwrap();
        s.save_new(d.path()).unwrap();
        assert_eq!(Snapshot::load(d.path()).unwrap().files, s.files);
    }
    #[test]
    fn rejects_invalid() {
        let d = tempdir().unwrap();
        let mut s = Snapshot::create(d.path(), vec![]).unwrap();
        s.file_count = 4;
        assert!(s.validate().is_err());
    }
    #[test]
    fn rejects_corrupt_records_and_scopes() {
        let d = tempdir().unwrap();
        let mut s = Snapshot::create(d.path(), vec![]).unwrap();
        s.files.push(FileRecord {
            path: "../escape".into(),
            hash: "a".repeat(64),
        });
        s.file_count = 1;
        assert!(s.validate().is_err());
        s.files[0].path = "ok".into();
        s.files[0].hash = "invalid".into();
        assert!(s.validate().is_err());
        s.files.clear();
        s.file_count = 0;
        s.allowed_scopes.push(AllowedPath {
            path: "../escape".into(),
            directory: true,
        });
        assert!(s.validate().is_err());
    }
}
