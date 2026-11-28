use crate::{Result, hasher, scanner, scope::AllowedPath};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 1;
pub const BASELINE_FILE: &str = "baseline.json";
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
        let dir = root.join(".scopediff");
        fs::create_dir_all(&dir)?;
        let path = Self::baseline_path(root);
        if path.exists() {
            return Err(
                "an active baseline already exists; run `scopediff reset --yes` first".into(),
            );
        }
        let temporary = dir.join(format!(".{BASELINE_FILE}.{}.tmp", std::process::id()));
        let data = serde_json::to_vec_pretty(self)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(&data)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        match fs::rename(&temporary, &path) {
            Ok(()) => Ok(()),
            Err(e) => {
                let _ = fs::remove_file(temporary);
                Err(e.into())
            }
        }
    }
    pub fn load(root: &Path) -> Result<Self> {
        let path = Self::baseline_path(root);
        let file = File::open(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Box::<dyn std::error::Error>::from(
                    "no active baseline; run `scopediff start` first",
                )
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
            if file.path.is_empty()
                || file.path.contains('\\')
                || !paths.insert(&file.path)
                || file.hash.len() != 64
                || !file.hash.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("baseline contains an invalid file record".into());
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
}
