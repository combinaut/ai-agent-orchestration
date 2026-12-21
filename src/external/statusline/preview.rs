use super::{Paths, env, publish, repository};
use crate::{
    domain::{statusline::Repository, usage::sample_line},
    external::usage,
};
use serde_json::Value;
use std::path::Path;

pub(crate) struct Preview {
    pub repo: Repository,
    pub style: String,
    pub usage: Option<String>,
}

impl Default for Preview {
    fn default() -> Self {
        let icons = Paths::from_env().is_ok_and(|paths| usage::icons(&paths.claude));
        Self {
            repo: Repository {
                name: "my-repo".into(),
                ..Repository::default()
            },
            style: String::new(),
            usage: Some(sample_line(true, icons)),
        }
    }
}

fn read(path: &Path) -> Option<Value> {
    serde_json::from_str(&publish::read(path).ok()?).ok()
}

impl Preview {
    pub(crate) fn probe() -> Self {
        let cwd = env::current_dir().unwrap_or_default();
        let Ok(paths) = Paths::from_env() else {
            return Self {
                usage: None,
                ..Self::default()
            };
        };
        Self::from_files(
            &cwd,
            paths.claude.root(),
            usage::line(&paths.claude, true, true),
        )
    }

    pub(crate) fn from_files(cwd: &Path, root: &Path, usage: Option<String>) -> Self {
        let mut repo = repository(&cwd.to_string_lossy(), None);
        if repo.name.is_empty() {
            repo.name = "my-repo".into();
        }
        let mut style = read(&root.join("settings.json"))
            .and_then(|v| v["outputStyle"].as_str().map(str::to_owned))
            .unwrap_or_default();
        for value in [&mut repo.name, &mut repo.branch, &mut repo.tree, &mut style] {
            *value = value.replace(char::is_control, "�");
        }
        Self { repo, style, usage }
    }
}
