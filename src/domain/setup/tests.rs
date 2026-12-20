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
            repo: "/kit".into(),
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

include!("tests/preflight.rs");
include!("tests/kit_links.rs");
include!("tests/settings_migration.rs");
include!("tests/settings_hooks.rs");
include!("tests/instructions.rs");
include!("tests/watcher_services.rs");
include!("tests/integrations.rs");
include!("tests/backup_policy.rs");
