use crate::{Result, snapshot::Snapshot};
use serde::Serialize;
use std::collections::BTreeMap;
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub kind: ChangeKind,
}
pub fn compare(baseline: &Snapshot, current: &Snapshot) -> Result<Vec<Change>> {
    let old: BTreeMap<_, _> = baseline.files.iter().map(|f| (&f.path, &f.hash)).collect();
    let new: BTreeMap<_, _> = current.files.iter().map(|f| (&f.path, &f.hash)).collect();
    let mut out = Vec::new();
    for (path, hash) in &new {
        match old.get(path) {
            None => out.push(Change {
                path: (*path).clone(),
                kind: ChangeKind::Added,
            }),
            Some(old_hash) if *old_hash != *hash => out.push(Change {
                path: (*path).clone(),
                kind: ChangeKind::Modified,
            }),
            _ => {}
        }
    }
    for path in old.keys().filter(|path| !new.contains_key(**path)) {
        out.push(Change {
            path: (*path).clone(),
            kind: ChangeKind::Deleted,
        });
    }
    out.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then_with(|| format!("{:?}", a.kind).cmp(&format!("{:?}", b.kind)))
    });
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::FileRecord;
    fn s(files: &[(&str, &str)]) -> Snapshot {
        Snapshot {
            schema_version: 1,
            project_root: "x".into(),
            hash_algorithm: "sha256".into(),
            created_at_unix_seconds: 0,
            file_count: files.len(),
            files: files
                .iter()
                .map(|(p, h)| FileRecord {
                    path: (*p).into(),
                    hash: (*h).into(),
                })
                .collect(),
            allowed_scopes: vec![],
            capture: None,
            git: None,
        }
    }
    #[test]
    fn finds_all_change_types() {
        let r = compare(&s(&[("a", "1"), ("b", "2")]), &s(&[("a", "3"), ("c", "4")])).unwrap();
        assert_eq!(r.len(), 3);
    }
}
