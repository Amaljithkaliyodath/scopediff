use crate::{
    Result,
    content::{self, CaptureConfig},
    hasher, scanner,
    scope::AllowedPath,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 1;
pub const BASELINE_FILE: &str = "baseline.json";
const MAX_BASELINE_BYTES: u64 = 128 * 1024 * 1024;
const MISSING_SESSION: &str =
    "No active ScopeDiff session.\nRun 'scopediff start --allow <path>' to begin.";

struct LimitedWriter<W> {
    inner: W,
    remaining: u64,
}
impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() as u64 > self.remaining {
            return Err(std::io::Error::other("baseline exceeds size limit"));
        }
        let n = self.inner.write(bytes)?;
        self.remaining -= n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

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
pub(crate) fn is_redirect(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    metadata.file_type().is_symlink() || (metadata.file_attributes() & 0x400 != 0)
}

#[cfg(not(windows))]
pub(crate) fn is_redirect(metadata: &fs::Metadata) -> bool {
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
    checked_file(&path).map_err(|e| {
        if e.downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            Box::<dyn std::error::Error>::from(MISSING_SESSION)
        } else {
            e
        }
    })?;
    Ok(path)
}

pub(crate) fn checked_file(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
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
        let file = File::open(path)?;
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
    Ok(())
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<Capture>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<crate::git::GitContext>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capture {
    pub config: CaptureConfig,
    pub files: Vec<CapturedFile>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapturedFile {
    pub path: String,
    pub content: Option<String>,
    pub skipped: Option<String>,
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
            capture: None,
            git: None,
        })
    }
    pub fn capture_content(&mut self, root: &Path, config: CaptureConfig) -> Result<()> {
        config.validate()?;
        let mut remaining = config.max_total_bytes;
        let mut captured = Vec::new();
        for file in &self.files {
            let item = if content::sensitive(&file.path) {
                Err("sensitive filename".to_owned())
            } else if remaining == 0 {
                Err("total capture limit exhausted".to_owned())
            } else {
                content::read_text(
                    &root.join(&file.path),
                    config.max_file_bytes.min(remaining),
                    &file.hash,
                )?
            };
            let (content, skipped) = match item {
                Ok(text) => {
                    remaining -= text.len() as u64;
                    (Some(text), None)
                }
                Err(reason) => (None, Some(reason)),
            };
            captured.push(CapturedFile {
                path: file.path.clone(),
                content,
                skipped,
            });
        }
        self.schema_version = 2;
        self.capture = Some(Capture {
            config,
            files: captured,
        });
        Ok(())
    }
    pub fn baseline_path(root: &Path) -> std::path::PathBuf {
        root.join(".scopediff").join(BASELINE_FILE)
    }
    pub fn save_new(&self, root: &Path) -> Result<()> {
        let dir = metadata_dir(root, true)?;
        self.save_to(&dir.join(BASELINE_FILE), u64::MAX)
    }
    pub(crate) fn save_to(&self, path: &Path, available: u64) -> Result<()> {
        self.validate()?;
        let dir = path.parent().ok_or("invalid baseline path")?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        let mut writer = LimitedWriter {
            inner: &mut file,
            remaining: MAX_BASELINE_BYTES,
        };
        serde_json::to_writer_pretty(&mut writer, self)?;
        writer.write_all(b"\n")?;
        if file.as_file().metadata()?.len() > available {
            return Err("aggregate baseline storage limit reached".into());
        }
        file.as_file().sync_all()?;
        file.persist_noclobber(path).map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                "An active baseline already exists. Run 'scopediff status' to inspect it or 'scopediff reset --yes' to remove it.".to_string()
            } else { format!("Cannot save baseline at {}: {}", path.display(), e.error) }
        })?;
        Ok(())
    }
    pub fn load(root: &Path) -> Result<Self> {
        let path = checked_baseline(root)?;
        Self::load_from(root, &path)
    }
    pub(crate) fn load_from(root: &Path, path: &Path) -> Result<Self> {
        checked_file(path)?;
        let file = File::open(path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Box::<dyn std::error::Error>::from(MISSING_SESSION)
            } else {
                Box::new(e) as Box<dyn std::error::Error>
            }
        })?;
        let mut bytes = Vec::new();
        file.take(MAX_BASELINE_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BASELINE_BYTES {
            return Err("baseline exceeds size limit".into());
        }
        let snapshot: Self =
            serde_json::from_slice(&bytes).map_err(|e| format!("invalid baseline JSON: {e}"))?;
        snapshot.validate()?;
        if snapshot.project_root != root.canonicalize()?.to_string_lossy() {
            return Err("baseline belongs to a different project root".into());
        }
        Ok(snapshot)
    }
    pub fn validate(&self) -> Result<()> {
        if let Some(git) = &self.git
            && (git.repository_root.is_empty()
                || git.repository_root.len() > 32_768
                || !matches!(git.state.as_str(), "normal" | "detached" | "unborn")
                || git.head.as_ref().is_some_and(|h| {
                    !matches!(h.len(), 40 | 64) || !h.bytes().all(|b| b.is_ascii_hexdigit())
                })
                || git
                    .branch
                    .as_ref()
                    .is_some_and(|b| b.len() > 1024 || b.chars().any(char::is_control)))
        {
            return Err("invalid Git baseline context".into());
        }
        if self.schema_version != SCHEMA_VERSION && self.schema_version != 2 {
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
        match (self.schema_version, &self.capture) {
            (1, None) => (),
            (2, Some(capture)) => {
                capture.config.validate()?;
                if capture.files.len() != self.files.len() {
                    return Err("baseline capture records do not match files".into());
                }
                let mut total = 0u64;
                for (item, file) in capture.files.iter().zip(&self.files) {
                    if item.path != file.path {
                        return Err("invalid capture path or order".into());
                    }
                    match (&item.content, &item.skipped) {
                        (Some(text), None) => {
                            if content::sensitive(&item.path)
                                || text.contains('\0')
                                || text.len() as u64 > capture.config.max_file_bytes
                                || content::digest(text.as_bytes()) != file.hash
                            {
                                return Err("invalid captured content".into());
                            }
                            total = total
                                .checked_add(text.len() as u64)
                                .ok_or("capture size overflow")?;
                        }
                        (None, Some(reason))
                            if matches!(
                                reason.as_str(),
                                "sensitive filename"
                                    | "total capture limit exhausted"
                                    | "file exceeds capture limit"
                                    | "binary file (NUL byte)"
                                    | "file is not UTF-8 text"
                            ) => {}
                        _ => return Err("invalid capture record".into()),
                    }
                }
                if total > capture.config.max_total_bytes {
                    return Err("capture exceeds total limit".into());
                }
            }
            _ => return Err("inconsistent baseline capture schema".into()),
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
