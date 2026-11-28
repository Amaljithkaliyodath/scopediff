use crate::{
    Result,
    diff::{Change, ChangeKind},
    scope::{AllowedPath, is_allowed},
};
use crate::{content, snapshot::Snapshot};
use serde::Serialize;
use std::path::Path;
#[derive(Serialize)]
pub struct Report {
    pub changes: Vec<ReportedChange>,
    pub total_changes: usize,
    pub out_of_scope_changes: usize,
    pub verification: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git: Option<crate::git::GitReport>,
}
#[derive(Serialize)]
pub struct ReportedChange {
    pub path: String,
    pub kind: ChangeKind,
    pub in_scope: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Detail>,
}
#[derive(Serialize)]
pub struct Detail {
    pub available: bool,
    pub reason: Option<String>,
    pub added_lines: Option<usize>,
    pub removed_lines: Option<usize>,
    pub truncated: bool,
    pub unified_diff: Option<String>,
}
fn unavailable(reason: &str) -> Detail {
    Detail {
        available: false,
        reason: Some(reason.into()),
        added_lines: None,
        removed_lines: None,
        truncated: false,
        unified_diff: None,
    }
}
fn safe(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_control() && c != '\n' {
                c.escape_default().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}
pub(crate) fn safe_path(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_control() {
                c.escape_default().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}
impl Report {
    pub fn new(changes: Vec<Change>, allowed: Vec<AllowedPath>) -> Self {
        let changes: Vec<_> = changes
            .into_iter()
            .map(|c| {
                let in_scope = is_allowed(&c.path, &allowed);
                ReportedChange {
                    path: c.path,
                    kind: c.kind,
                    in_scope,
                    detail: None,
                }
            })
            .collect();
        let out = changes.iter().filter(|c| !c.in_scope).count();
        Self {
            total_changes: changes.len(),
            out_of_scope_changes: out,
            verification: if out == 0 {
                "passed".into()
            } else {
                "failed".into()
            },
            changes,
            git: None,
        }
    }
    pub fn has_out_of_scope(&self) -> bool {
        self.out_of_scope_changes > 0
    }
    pub fn add_details(
        &mut self,
        root: &Path,
        baseline: &Snapshot,
        current: &Snapshot,
    ) -> Result<()> {
        let mut output_bytes = 0usize;
        for (index, change) in self.changes.iter_mut().enumerate() {
            if index >= 128 || output_bytes >= 1024 * 1024 {
                change.detail = Some(unavailable("report detail limit exceeded"));
                continue;
            }
            let Some(capture) = &baseline.capture else {
                change.detail = Some(unavailable("baseline was created without content capture"));
                continue;
            };
            if content::sensitive(&change.path) {
                change.detail = Some(unavailable("sensitive filename"));
                continue;
            }
            let old = match change.kind {
                ChangeKind::Added => "",
                _ => match capture.files.iter().find(|f| f.path == change.path) {
                    Some(item) => match &item.content {
                        Some(text) => text,
                        None => {
                            change.detail = Some(unavailable(
                                item.skipped
                                    .as_deref()
                                    .unwrap_or("baseline content unavailable"),
                            ));
                            continue;
                        }
                    },
                    None => {
                        change.detail = Some(unavailable("baseline content unavailable"));
                        continue;
                    }
                },
            };
            let new_text = match change.kind {
                ChangeKind::Deleted => String::new(),
                _ => {
                    let file = current
                        .files
                        .iter()
                        .find(|f| f.path == change.path)
                        .ok_or("missing current file record")?;
                    match content::read_text(
                        &root.join(&change.path),
                        capture.config.max_file_bytes,
                        &file.hash,
                    )? {
                        Ok(text) => text,
                        Err(reason) => {
                            change.detail = Some(unavailable(&reason));
                            continue;
                        }
                    }
                }
            };
            let old_lines = old.lines().count();
            let new_lines = new_text.lines().count();
            if old.len() + new_text.len() > 262_144
                || old_lines + new_lines > 2000
                || old_lines.saturating_mul(new_lines) > 100_000
            {
                change.detail = Some(unavailable("diff computation limit exceeded"));
                continue;
            }
            let diff = similar::TextDiff::from_lines(old, &new_text);
            let mut added = 0;
            let mut removed = 0;
            for item in diff.iter_all_changes() {
                match item.tag() {
                    similar::ChangeTag::Insert => added += 1,
                    similar::ChangeTag::Delete => removed += 1,
                    similar::ChangeTag::Equal => (),
                }
            }
            let path = safe_path(&change.path);
            let unified = diff
                .unified_diff()
                .context_radius(3)
                .header(&format!("a/{path}"), &format!("b/{path}"))
                .to_string();
            let safe_diff = safe(&unified);
            output_bytes = output_bytes.saturating_add(safe_diff.len());
            if safe_diff.len() > 262_144 || output_bytes > 1024 * 1024 {
                change.detail = Some(Detail {
                    available: true,
                    reason: Some("diff output exceeds limit".into()),
                    added_lines: Some(added),
                    removed_lines: Some(removed),
                    truncated: true,
                    unified_diff: None,
                });
            } else {
                change.detail = Some(Detail {
                    available: true,
                    reason: None,
                    added_lines: Some(added),
                    removed_lines: Some(removed),
                    truncated: false,
                    unified_diff: Some(safe_diff),
                });
            }
        }
        Ok(())
    }
    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
    pub fn print_text(&self) {
        if self.changes.is_empty() {
            println!("No changes detected.\nVerification: PASSED");
            return;
        }
        for change in &self.changes {
            let kind = match change.kind {
                ChangeKind::Added => "Added",
                ChangeKind::Modified => "Modified",
                ChangeKind::Deleted => "Deleted",
            };
            let scope = if change.in_scope {
                "in scope"
            } else {
                "OUT OF SCOPE"
            };
            println!("{kind:8} {scope:12} {}", safe_path(&change.path));
            if let Some(detail) = &change.detail {
                if let Some(diff) = &detail.unified_diff {
                    print!("{diff}");
                }
                if let (Some(added), Some(removed)) = (detail.added_lines, detail.removed_lines) {
                    println!("  Lines: +{added} -{removed}");
                }
                if let Some(reason) = &detail.reason {
                    println!("  Diff unavailable or truncated: {}", safe(reason));
                }
            }
        }
        println!(
            "\nTotal changes: {}\nIn-scope changes: {}\nOut-of-scope changes: {}\nVerification: {}",
            self.total_changes,
            self.total_changes - self.out_of_scope_changes,
            self.out_of_scope_changes,
            self.verification.to_uppercase()
        );
    }
}
