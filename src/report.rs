use crate::{
    Result,
    diff::{Change, ChangeKind},
    scope::{AllowedPath, is_allowed},
};
use serde::Serialize;
#[derive(Serialize)]
pub struct Report {
    pub changes: Vec<ReportedChange>,
    pub total_changes: usize,
    pub out_of_scope_changes: usize,
    pub verification: String,
}
#[derive(Serialize)]
pub struct ReportedChange {
    pub path: String,
    pub kind: ChangeKind,
    pub in_scope: bool,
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
        }
    }
    pub fn has_out_of_scope(&self) -> bool {
        self.out_of_scope_changes > 0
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
            println!("{kind:8} {scope:12} {}", change.path);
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
