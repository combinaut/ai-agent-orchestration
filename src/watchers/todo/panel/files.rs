use super::super::{Paths, submissions};
use super::Path;

pub(in crate::watchers::todo) struct Files {
    pub base: std::path::PathBuf,
    pub state: std::path::PathBuf,
    pub output: std::path::PathBuf,
    pub status: std::path::PathBuf,
    pub questions: std::path::PathBuf,
}

impl Files {
    pub(in crate::watchers::todo) fn resolve(
        paths: &Paths,
        base: &Path,
        cfg: &crate::domain::settings::Values,
    ) -> Self {
        let path = |key, name| {
            paths
                .claude
                .runtime_file(submissions::directory(base, cfg, key, name))
        };
        Self {
            base: base.to_owned(),
            status: crate::external::status_file::directory(
                paths.claude.root(),
                &cfg["ORCH_USER_TODO_STATUS_DIR"],
            ),
            state: path("ORCH_USER_TODO_STATE", "user-todo.state.json"),
            output: path("ORCH_USER_TODO_OUTPUT", "user-todo.md"),
            questions: path("ORCH_USER_QUESTIONS_DIR", "questions"),
        }
    }
}
