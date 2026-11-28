use crate::{Result, storage};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 1024 * 1024;
const MAX_RECORDS: usize = 500;
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub session: String,
    pub timestamp: u64,
    pub baseline_created: u64,
    pub total_changes: usize,
    pub in_scope_changes: usize,
    pub out_of_scope_changes: usize,
    pub verification: String,
}
impl Record {
    pub fn new(session: &str, baseline_created: u64, total: usize, outside: usize) -> Result<Self> {
        Ok(Self {
            session: session.into(),
            timestamp: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
            baseline_created,
            total_changes: total,
            in_scope_changes: total - outside,
            out_of_scope_changes: outside,
            verification: if outside == 0 { "passed" } else { "failed" }.into(),
        })
    }
    fn validate(&self) -> Result<()> {
        if self.session != "default" {
            crate::session_name::validate(&self.session)?;
        }
        if self.in_scope_changes.checked_add(self.out_of_scope_changes) != Some(self.total_changes)
            || (self.verification != "passed" && self.verification != "failed")
            || (self.verification == "passed") != (self.out_of_scope_changes == 0)
        {
            return Err("invalid history record".into());
        }
        Ok(())
    }
}
fn read(root: &Path) -> Result<Vec<Record>> {
    let dir = crate::snapshot::metadata_dir(root, false)?;
    let path = dir.join("history.json");
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
        Ok(m) if m.len() > MAX_BYTES => return Err("history exceeds size limit".into()),
        Ok(_) => (),
    }
    crate::snapshot::checked_file(&path)?;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("history exceeds size limit".into());
    }
    let records: Vec<Record> =
        serde_json::from_slice(&bytes).map_err(|e| format!("invalid history: {e}"))?;
    if records.len() > MAX_RECORDS {
        return Err("history has too many records".into());
    }
    for record in &records {
        record.validate()?;
    }
    Ok(records)
}
pub fn append(root: &Path, record: Record) -> Result<()> {
    let _guard = storage::lock(root)?;
    record.validate()?;
    let mut records = read(root)?;
    records.push(record);
    if records.len() > MAX_RECORDS {
        records.remove(0);
    }
    let dir = crate::snapshot::metadata_dir(root, false)?;
    let data = serde_json::to_vec(&records)?;
    if data.len() as u64 > MAX_BYTES {
        return Err("history exceeds size limit".into());
    }
    let path = dir.join("history.json");
    match fs::symlink_metadata(&path) {
        Ok(_) => crate::snapshot::checked_file(&path)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
    temp.write_all(&data)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
pub fn show(root: &Path, name: Option<&str>, limit: usize, json: bool) -> Result<()> {
    if let Some(name) = name.filter(|name| *name != "default") {
        crate::session_name::validate(name)?;
    }
    if limit == 0 || limit > MAX_RECORDS {
        return Err("history limit must be between 1 and 500".into());
    }
    let _guard = storage::lock(root)?;
    let records = read(root)?;
    let filtered: Vec<_> = records
        .into_iter()
        .rev()
        .filter(|r| name.is_none_or(|n| r.session == n))
        .take(limit)
        .collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&filtered)?);
    } else if filtered.is_empty() {
        println!("No verification history.");
    } else {
        for r in filtered {
            println!(
                "{} {} {} ({} changes, {} out of scope)",
                r.timestamp, r.session, r.verification, r.total_changes, r.out_of_scope_changes
            );
        }
    }
    Ok(())
}

pub fn clear(root: &Path, yes: bool) -> Result<()> {
    if !yes {
        return Err("history clear requires --yes".into());
    }
    let _guard = storage::lock(root)?;
    let path = crate::snapshot::metadata_dir(root, false)?.join("history.json");
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
        Ok(_) => {
            crate::snapshot::checked_file(&path)?;
            fs::remove_file(path)?;
        }
    }
    println!("History cleared.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retention_keeps_latest_500_and_rejects_corruption() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..505 {
            let record = Record {
                session: "default".into(),
                timestamp: i,
                baseline_created: 1,
                total_changes: 0,
                in_scope_changes: 0,
                out_of_scope_changes: 0,
                verification: "passed".into(),
            };
            append(d.path(), record).unwrap();
        }
        let records = read(d.path()).unwrap();
        assert_eq!(records.len(), 500);
        assert_eq!(records[0].timestamp, 5);
        assert_eq!(records[499].timestamp, 504);
        std::fs::write(d.path().join(".scopediff/history.json"), b"broken").unwrap();
        assert!(read(d.path()).is_err());
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(d.path().join(".scopediff/history.json"))
            .unwrap();
        file.set_len(MAX_BYTES + 1).unwrap();
        assert!(read(d.path()).is_err());
    }
}
