use crate::{Result, scope::AllowedPath, snapshot::Snapshot};
use std::fs;
use std::path::Path;
pub fn start(root: &Path, allowed: Vec<AllowedPath>) -> Result<()> {
    let snapshot = Snapshot::create(root, allowed)?;
    snapshot.save_new(root)?;
    println!("Baseline created with {} files.", snapshot.file_count);
    Ok(())
}
pub fn status(root: &Path) -> Result<()> {
    let snapshot = Snapshot::load(root)?;
    println!(
        "ScopeDiff baseline is active.\nProject: {}\nFiles: {}\nCreated (Unix seconds): {}\nAlgorithm: {}",
        snapshot.project_root,
        snapshot.file_count,
        snapshot.created_at_unix_seconds,
        snapshot.hash_algorithm
    );
    if snapshot.allowed_scopes.is_empty() {
        println!("Allowed paths: none (all changes will be out of scope)");
    } else {
        println!("Allowed paths:");
        for scope in snapshot.allowed_scopes {
            println!("  {}{}", scope.path, if scope.directory { "/" } else { "" });
        }
    }
    Ok(())
}
pub fn reset(root: &Path, yes: bool) -> Result<()> {
    if !yes {
        return Err("reset requires explicit confirmation: run `scopediff reset --yes`".into());
    }
    let path = crate::snapshot::checked_baseline(root)?;
    fs::remove_file(path)?;
    println!("ScopeDiff baseline removed. No project source files were changed.");
    Ok(())
}
