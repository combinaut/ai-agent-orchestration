use crate::{
    domain::statusline::Prompt,
    external::{statusline, usage},
    paths::Paths,
};
use std::{
    io::{self, Read},
    process::ExitCode,
};

pub(super) fn run() -> ExitCode {
    let Ok(paths) = Paths::from_env() else {
        return ExitCode::FAILURE;
    };
    let p = Prompt(serde_json::from_reader(io::stdin().lock().take(1_048_576)).unwrap_or_default());
    statusline::publish(paths.claude.root(), &p);
    let blocks = statusline::blocks(&paths);
    let cwd = p.0["workspace"]["current_dir"].as_str().unwrap_or_default();
    let repo = if !cwd.is_empty()
        && blocks
            .split(',')
            .any(|b| matches!(b, "repo" | "branch" | "worktree"))
    {
        statusline::repository(cwd, Some(paths.claude.home()))
    } else {
        crate::domain::statusline::Repository::default()
    };
    let usage = blocks
        .split(',')
        .any(|b| b == "usage")
        .then(|| {
            let cached = usage::line(&paths, true, true);
            let _ = usage::statusline::schedule(&paths.claude);
            cached
        })
        .flatten();
    println!("{}", p.render(&blocks, &repo, usage.as_deref()));
    ExitCode::SUCCESS
}
