use crate::{Result, scope::AllowedPath, snapshot::Snapshot};
use std::fs;
use std::path::Path;
pub fn start(
    root: &Path,
    allowed: Vec<AllowedPath>,
    capture: Option<crate::content::CaptureConfig>,
    name: Option<&str>,
    git: Option<crate::git::GitContext>,
) -> Result<()> {
    if let Some(name) = name {
        crate::session_name::validate(name)?;
    }
    if let Some(config) = &capture {
        config.validate()?;
        eprintln!("Warning: captured content may contain confidential source code.");
    }
    let mut snapshot = Snapshot::create(root, allowed)?;
    snapshot.git = git;
    if let Some(config) = capture {
        snapshot.capture_content(root, config)?;
    }
    crate::storage::save(root, name, &snapshot)?;
    println!("Baseline created with {} files.", snapshot.file_count);
    Ok(())
}
pub fn status(root: &Path, name: Option<&str>) -> Result<()> {
    let snapshot = crate::storage::load(root, name)?;
    if let Some(name) = name {
        println!("Session: {name}");
    }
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
pub fn reset(root: &Path, yes: bool, name: Option<&str>) -> Result<()> {
    if !yes {
        return Err("reset requires explicit confirmation: run `scopediff reset --yes`".into());
    }
    if let Some(name) = name {
        crate::session_name::validate(name)?;
    }
    if name.is_none() {
        crate::snapshot::checked_baseline(root)?;
    } else {
        crate::storage::load(root, name)?;
    }
    let _guard = crate::storage::lock(root)?;
    let path = if name.is_none() {
        crate::snapshot::checked_baseline(root)?
    } else {
        let path = crate::storage::path(root, name, false)?;
        crate::snapshot::checked_file(&path)?;
        path
    };
    fs::remove_file(path)?;
    println!("ScopeDiff baseline removed. No project source files were changed.");
    Ok(())
}

#[derive(serde::Serialize)]
struct Summary {
    name: String,
    created_at_unix_seconds: u64,
    file_count: usize,
    content_capture: bool,
    captured_bytes: usize,
    baseline_bytes: u64,
    allowed_paths: usize,
}
pub fn list(root: &Path, json: bool) -> Result<()> {
    let _guard = crate::storage::lock(root)?;
    let mut summaries = Vec::new();
    for (name, path) in crate::storage::enumerate(root)? {
        let snap = Snapshot::load_from(root, &path)?;
        summaries.push(Summary {
            name,
            created_at_unix_seconds: snap.created_at_unix_seconds,
            file_count: snap.file_count,
            content_capture: snap.capture.is_some(),
            captured_bytes: snap.capture.as_ref().map_or(0, |c| {
                c.files
                    .iter()
                    .filter_map(|f| f.content.as_ref())
                    .map(String::len)
                    .sum()
            }),
            baseline_bytes: fs::metadata(path)?.len(),
            allowed_paths: snap.allowed_scopes.len(),
        });
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&summaries)?);
    } else if summaries.is_empty() {
        println!("No active sessions.");
    } else {
        for s in summaries {
            println!(
                "{}: {} files, {} baseline bytes, {} allowed paths, capture {} ({} bytes), created {}",
                s.name,
                s.file_count,
                s.baseline_bytes,
                s.allowed_paths,
                if s.content_capture {
                    "enabled"
                } else {
                    "disabled"
                },
                s.captured_bytes,
                s.created_at_unix_seconds
            );
        }
    }
    Ok(())
}
