use super::schema::{Kind, Setting};
use super::validate::quoted;
use std::collections::HashSet;

use crate::domain::agents::providers::TOOLS;
pub(crate) const PROVIDERS: &[&str] = &[
    TOOLS[0].id,
    TOOLS[1].id,
    TOOLS[4].id,
    TOOLS[3].id,
    TOOLS[2].id,
];
pub(crate) const TIERS: &[&str] = &["haiku", "sonnet", "opus", "fable"];
pub(crate) const BLOCKS: &[&str] = &[
    "model", "context", "repo", "worktree", "branch", "style", "usage",
];

pub(super) fn check(kind: Kind, items: &[&str]) -> Result<(), String> {
    let choices = match kind {
        Kind::Providers => PROVIDERS,
        Kind::Tiers => TIERS,
        Kind::Blocks => BLOCKS,
        _ => return Ok(()),
    };
    if kind == Kind::Tiers && items.is_empty() {
        return Err(format!("must name at least one of {}", choices.join(", ")));
    }
    if let Some(item) = items.iter().find(|v| !choices.contains(v)) {
        return Err(format!(
            "unknown entry {}; known: {}",
            quoted(item),
            choices.join(", ")
        ));
    }
    if kind == Kind::Blocks {
        let mut seen = HashSet::new();
        if let Some(item) = items.iter().find(|&&v| !seen.insert(v)) {
            return Err(format!("duplicate entry {}", quoted(item)));
        }
    }
    if kind == Kind::Providers && !items.is_empty() && !items.contains(&"claude") {
        return Err(
            "must include \"claude\" (the Coordinator and the architects run on it)".into(),
        );
    }
    Ok(())
}

pub(super) fn joined(setting: &Setting, items: &[&str], home: &str) -> Result<String, String> {
    let sep = match setting.kind {
        Kind::List(c) => c,
        Kind::Paths => ':',
        _ => ',',
    };
    let what = if sep == ' ' {
        "whitespace".into()
    } else {
        format!("\"{sep}\"")
    };
    for item in items {
        let invalid = if sep == ' ' {
            item.contains(char::is_whitespace)
        } else {
            item.contains(sep)
        };
        if invalid || item.is_empty() {
            return Err(format!(
                "entry {} is empty or contains {what}, which separates entries",
                quoted(item)
            ));
        }
    }
    check(setting.kind, items)?;
    Ok(items
        .iter()
        .map(|v| setting.expand(v, home))
        .collect::<Vec<_>>()
        .join(&sep.to_string()))
}
