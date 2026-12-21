use super::{Paths, env, publish, repository};
use crate::{
    domain::{statusline::Repository, usage},
    external::usage::icons,
};
use serde_json::Value;
use std::path::Path;

pub(crate) struct Preview {
    pub repo: Repository,
    pub style: String,
    pub usage: String,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            repo: Repository {
                name: "my-repo".into(),
                ..Repository::default()
            },
            style: String::new(),
            usage: usage::sample_line(true),
        }
    }
}

fn read(path: &Path) -> Option<Value> {
    serde_json::from_str(&publish::read(path).ok()?).ok()
}

impl Preview {
    pub(crate) fn probe() -> Self {
        let cwd = env::current_dir().unwrap_or_default();
        let color = env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
        let Ok(paths) = Paths::from_env() else {
            return Self::default();
        };
        Self::from_files(
            &cwd,
            paths.claude.root(),
            crate::external::popup::now(),
            color,
            || icons(&paths.claude),
        )
    }

    pub(crate) fn from_files(
        cwd: &Path,
        root: &Path,
        now: f64,
        color: bool,
        icons: impl FnOnce() -> bool,
    ) -> Self {
        let usage = read(&root.join("coordinator/usage-cache.json")).map_or_else(
            || usage::sample_line(color),
            |cache| usage::line(&cache, now, color, icons()),
        );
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
