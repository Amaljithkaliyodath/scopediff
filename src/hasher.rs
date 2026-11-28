use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

pub fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let before = file.metadata()?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];

    loop {
        let bytes_read = file.read(&mut buffer)?;

        if bytes_read == 0 {
            break;
        }

        hasher.update(&buffer[..bytes_read]);
    }

    let after = file.metadata()?;
    if before.len() != after.len() || before.modified()? != after.modified()? {
        return Err(io::Error::other(format!(
            "file changed while hashing: {}",
            path.display()
        )));
    }
    let result = hasher.finalize();

    let hash: String = result.iter().map(|byte| format!("{:02x}", byte)).collect();

    Ok(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_sha256_known_value() {
        let result = Sha256::digest(b"hello");

        let hash: String = result.iter().map(|byte| format!("{:02x}", byte)).collect();

        assert_eq!(
            hash,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }

    #[test]
    fn test_hash_file() -> io::Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("test.txt");

        fs::write(&path, b"hello")?;

        let result = hash_file(&path);

        let hash = result?;

        assert_eq!(
            hash,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );

        Ok(())
    }

    #[test]
    fn hashes_empty_and_large_files() -> io::Result<()> {
        let dir = tempdir()?;
        let empty = dir.path().join("empty");
        let large = dir.path().join("large");
        fs::write(&empty, [])?;
        fs::write(&large, vec![b'x'; 20_000])?;
        assert_eq!(
            hash_file(&empty)?,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(hash_file(&large)?.len(), 64);
        assert!(hash_file(&dir.path().join("missing")).is_err());
        Ok(())
    }
}
