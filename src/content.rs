use crate::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

pub const DEFAULT_FILE: u64 = 1024 * 1024;
pub const DEFAULT_TOTAL: u64 = 50 * 1024 * 1024;
pub const HARD_FILE: u64 = 4 * 1024 * 1024;
pub const HARD_TOTAL: u64 = 64 * 1024 * 1024;
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureConfig {
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
}
impl CaptureConfig {
    pub fn validate(&self) -> Result<()> {
        if self.max_file_bytes == 0
            || self.max_file_bytes > HARD_FILE
            || self.max_total_bytes == 0
            || self.max_total_bytes > HARD_TOTAL
            || self.max_file_bytes > self.max_total_bytes
        {
            return Err(
                "capture limits must be positive, file <= total, file <= 4 MiB and total <= 64 MiB"
                    .into(),
            );
        }
        Ok(())
    }
}

pub fn sensitive(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    name.starts_with(".env")
        || name.contains("credential")
        || name.contains("secret")
        || name.contains("password")
        || name.contains("private")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || [".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".crt"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

pub fn read_text(
    path: &Path,
    limit: u64,
    expected_hash: &str,
) -> Result<std::result::Result<String, String>> {
    let mut file = File::open(path)?;
    let metadata = file.metadata()?;
    if metadata.len() > limit {
        return Ok(Err("file exceeds capture limit".into()));
    }
    let mut bytes = Vec::new();
    file.by_ref().take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Ok(Err("file exceeds capture limit".into()));
    }
    let actual = digest(&bytes);
    if actual != expected_hash {
        return Err(io::Error::other(format!("file changed during capture: {path:?}")).into());
    }
    if bytes.contains(&0) {
        return Ok(Err("binary file (NUL byte)".into()));
    }
    Ok(String::from_utf8(bytes).map_err(|_| "file is not UTF-8 text".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sensitive_names_are_case_insensitive() {
        for name in [
            "config/SECRET.JSON",
            "x/PRIVATE.KEY",
            "x/ID_RSA",
            "x/CREDENTIALS.JSON",
            "x/STORE.P12",
        ] {
            assert!(sensitive(name), "{name}");
        }
        assert!(!sensitive("src/main.rs"));
    }
    #[test]
    fn changed_content_does_not_match_authoritative_hash() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("a");
        std::fs::write(&path, "changed").unwrap();
        assert!(read_text(&path, 20, &digest(b"original")).is_err());
    }
}
