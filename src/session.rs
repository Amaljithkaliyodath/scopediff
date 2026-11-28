use crate::{Result, scope::AllowedPath, snapshot::Snapshot};
use std::fs;
use std::path::Path;
pub fn start(
    root: &Path,
    allowed: Vec<AllowedPath>,
    capture: Option<crate::content::CaptureConfig>,
) -> Result<()> {
    if let Some(config) = &capture {
        config.validate()?;
        eprintln!("Warning: captured content may contain confidential source code.");
    }
    let mut snapshot = Snapshot::create(root, allowed)?;
    if let Some(config) = capture {
        snapshot.capture_content(root, config)?;
    }
    snapshot.save_new(root)?;
    println!("Baseline created with {} files.", snapshot.file_count);
    Ok(())
}
pub fn status(root: &Path) -> Result<()> {
    let snapshot = Snapshot::load(root)?;
    println!(
        "ScopeDiff baseline is active.\nProject: {}\nFiles: {}\nCreated (Unix seconds): {}\nAlgorithm: {}",
        crate::report::safe_path(&snapshot.project_root),
        snapshot.file_count,
        snapshot.created_at_unix_seconds,
        snapshot.hash_algorithm
    );
    if let Some(capture) = &snapshot.capture {
        let files = capture.files.iter().filter(|f| f.content.is_some()).count();
        let size: usize = capture
            .files
            .iter()
            .filter_map(|f| f.content.as_ref())
            .map(String::len)
            .sum();
        println!(
            "Content capture: enabled ({files} files, {size} bytes, {} skipped; limits: {} per file, {} total)",
            capture.files.len() - files,
            capture.config.max_file_bytes,
            capture.config.max_total_bytes
        );
    } else {
        println!("Content capture: disabled");
    }
    if snapshot.allowed_scopes.is_empty() {
        println!("Allowed paths: none (all changes will be out of scope)");
    } else {
        println!("Allowed paths:");
        for scope in snapshot.allowed_scopes {
            println!(
                "  {}{}",
                crate::report::safe_path(&scope.path),
                if scope.directory { "/" } else { "" }
            );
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
