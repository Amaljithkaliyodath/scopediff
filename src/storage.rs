use crate::{
    Result, session_name,
    snapshot::{self, Snapshot},
};
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAX_SESSIONS: usize = 10;
const MAX_BYTES: u64 = 256 * 1024 * 1024;

pub struct Guard {
    _file: File,
}
pub fn lock(root: &Path) -> Result<Guard> {
    let dir = snapshot::metadata_dir(root, true)?;
    let path = dir.join("lock");
    let file = match OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            snapshot::checked_file(&path)?;
            OpenOptions::new().read(true).write(true).open(&path)?
        }
        Err(e) => return Err(e.into()),
    };
    snapshot::checked_file(&path)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Guard { _file: file }),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(e) => return Err(format!("could not acquire ScopeDiff lock: {e}").into()),
        }
    }
}

pub fn sessions_dir(root: &Path, create: bool) -> Result<PathBuf> {
    let dir = snapshot::metadata_dir(root, create)?.join("sessions");
    if create {
        match fs::create_dir(&dir) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
    }
    let meta = fs::symlink_metadata(&dir)?;
    if !meta.is_dir() || snapshot::is_redirect(&meta) {
        return Err("unsafe sessions directory".into());
    }
    Ok(dir)
}

pub fn path(root: &Path, name: Option<&str>, create: bool) -> Result<PathBuf> {
    match name {
        None => Ok(snapshot::metadata_dir(root, create)?.join("baseline.json")),
        Some(name) => {
            session_name::validate(name)?;
            Ok(sessions_dir(root, create)?.join(format!("{name}.json")))
        }
    }
}

pub fn load(root: &Path, name: Option<&str>) -> Result<Snapshot> {
    if name.is_none() {
        return Snapshot::load(root);
    }
    let name = name.unwrap_or_default();
    session_name::validate(name)?;
    let path = path(root, Some(name), false).map_err(|e| {
        if e.downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            Box::<dyn std::error::Error>::from(format!("session '{name}' not found"))
        } else {
            e
        }
    })?;
    match Snapshot::load_from(root, &path) {
        Ok(s) => Ok(s),
        Err(e)
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
        {
            Err(format!("session '{name}' not found").into())
        }
        Err(e) => Err(e),
    }
}

pub fn enumerate(root: &Path) -> Result<Vec<(String, PathBuf)>> {
    let dir = match snapshot::metadata_dir(root, false) {
        Ok(dir) => dir,
        Err(e)
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Ok(vec![]);
        }
        Err(e) => return Err(e),
    };
    let mut entries = Vec::new();
    let default = dir.join("baseline.json");
    match fs::symlink_metadata(&default) {
        Ok(_) => {
            snapshot::checked_file(&default)?;
            entries.push(("default".into(), default));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    let sessions = dir.join("sessions");
    match fs::symlink_metadata(&sessions) {
        Ok(m) if m.is_dir() && !snapshot::is_redirect(&m) => (),
        Ok(_) => return Err("unsafe sessions directory".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(entries),
        Err(e) => return Err(e.into()),
    }
    for (i, item) in fs::read_dir(&sessions)?.enumerate() {
        if i >= 1000 {
            return Err("sessions directory has too many entries".into());
        }
        let item = item?;
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| "invalid session filename")?;
        let stem = name
            .strip_suffix(".json")
            .ok_or("unexpected sessions directory entry")?;
        session_name::validate(stem)?;
        snapshot::checked_file(&item.path())?;
        entries.push((stem.to_owned(), item.path()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

pub fn save(root: &Path, name: Option<&str>, snapshot: &Snapshot) -> Result<()> {
    if let Some(name) = name {
        session_name::validate(name)?;
    }
    let _guard = lock(root)?;
    let entries = enumerate(root)?;
    if entries.len() >= MAX_SESSIONS {
        return Err("session limit reached (10); reset an unneeded session first".into());
    }
    let mut total = 0u64;
    for (_, path) in entries {
        total = total
            .checked_add(fs::metadata(path)?.len())
            .ok_or("storage size overflow")?;
    }
    let available = MAX_BYTES
        .checked_sub(total)
        .ok_or("aggregate baseline storage limit reached")?;
    let dest = path(root, name, true)?;
    match fs::symlink_metadata(&dest) {
        Ok(_) => {
            snapshot::checked_file(&dest)?;
            return Err(if let Some(name)=name { format!("session '{name}' already exists; reset it explicitly before starting again") } else { "An active baseline already exists. Run 'scopediff status' to inspect it or 'scopediff reset --yes' to remove it.".into() }.into());
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    snapshot.save_to(&dest, available)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregate_limit_rejects_new_session_without_removing_existing_files() {
        let d = tempfile::tempdir().unwrap();
        let snapshot = Snapshot::create(d.path(), vec![]).unwrap();
        let dir = snapshot::metadata_dir(d.path(), true).unwrap();
        let sessions = sessions_dir(d.path(), true).unwrap();
        let a = File::create(dir.join("baseline.json")).unwrap();
        a.set_len(128 * 1024 * 1024).unwrap();
        drop(a);
        let b = File::create(sessions.join("other.json")).unwrap();
        b.set_len(128 * 1024 * 1024).unwrap();
        drop(b);
        assert!(save(d.path(), Some("new"), &snapshot).is_err());
        assert!(dir.join("baseline.json").exists());
        assert!(sessions.join("other.json").exists());
        assert!(!sessions.join("new.json").exists());
    }
}
