use super::*;
use config::Settings;
use hooks::Change;
use serde_json::json;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

fn fixture() -> Facts {
    Facts {
        layout: Layout {
            home: "/home/me".into(),
            orch: "/home/me/.orch".into(),
            repo: "/kit".into(),
            executable: "/home/me/.local/bin/orch".into(),
            codex: "/custom".into(),
            ..Layout::default()
        },
        settings: Settings::parse("/home/me/.claude/orchestration.toml".into(), "").unwrap(),
        instructions: Instructions {
            snippet: "start\nbody\nend\n".into(),
            ..Instructions::default()
        },
        ..Facts::default()
    }
}

fn refused(f: &Facts) -> bool {
    matches!(plan(f).as_slice(), [Action::Refuse(_)])
}

fn link(target: &str) -> Entry {
    Entry::Link {
        target: target.into(),
        resolved: Some(target.into()),
        content: None,
    }
}

fn assert_protected(actions: &[Action], path: &Path) {
    assert!(
        actions
            .windows(2)
            .any(|pair| pair == [Action::Backup(path.into()), Action::Write(path.into())])
    );
}

mod backup_policy;
mod first_run;
mod global_rules;
mod guard_setup;
mod instructions;
mod integrations;
mod kit_links;
mod permissions;
mod preflight;
mod review_skills;
mod settings_hooks;
mod settings_migration;
mod watcher_services;
