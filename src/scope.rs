use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Component, Path};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AllowedPath {
    pub path: String,
    pub directory: bool,
}

pub fn valid_stored_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains(':')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

pub fn parse_allowed(root: &Path, values: &[String]) -> Result<Vec<AllowedPath>> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for raw in values {
        if raw.is_empty() {
            return Err("allowed paths cannot be empty".into());
        }
        let directory = raw.ends_with('/') || raw.ends_with('\\') || root.join(raw).is_dir();
        let path = Path::new(raw);
        if path.is_absolute()
            || path.components().any(|c| {
                matches!(
                    c,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err(format!(
                "unsafe allowed path `{raw}`; use a relative path inside the project"
            )
            .into());
        }
        let normalized = path
            .components()
            .filter_map(|c| match c {
                Component::Normal(p) => Some(p.to_string_lossy()),
                Component::CurDir => None,
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/");
        if normalized.is_empty() {
            return Err(format!("ambiguous allowed path `{raw}`").into());
        }
        if !valid_stored_path(&normalized) {
            return Err(format!("unsafe allowed path `{raw}`").into());
        }
        let key = format!("{directory}:{normalized}");
        if seen.insert(key) {
            result.push(AllowedPath {
                path: normalized,
                directory,
            });
        }
    }
    result.sort_by(|a, b| a.path.cmp(&b.path).then(a.directory.cmp(&b.directory)));
    Ok(result)
}
pub fn is_allowed(path: &str, allowed: &[AllowedPath]) -> bool {
    allowed.iter().any(|rule| {
        path == rule.path
            || (rule.directory
                && path
                    .strip_prefix(&rule.path)
                    .is_some_and(|rest| rest.starts_with('/')))
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    #[test]
    fn directory_boundaries_are_safe() {
        let d = tempdir().unwrap();
        let a = parse_allowed(d.path(), &["src/".into()]).unwrap();
        assert!(is_allowed("src/a.rs", &a));
        assert!(!is_allowed("src-backup/a.rs", &a));
    }
    #[test]
    fn rejects_parent_paths() {
        assert!(parse_allowed(tempdir().unwrap().path(), &["../x".into()]).is_err());
    }
}
