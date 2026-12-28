mod discovery;
mod topology;
pub(crate) use discovery::{Discovery, Found, discover};
use std::io;
pub(crate) use topology::{PaneInfo, Work, Workspace, load, load_with_roots};
pub(crate) type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("{0}")]
    Unavailable(String),
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Agent(#[from] super::agents::Error),
    #[error("{0}")]
    Settings(#[from] crate::SettingsError),
}
pub(crate) struct Failure {
    pub code: Option<u32>,
    pub detail: String,
}
impl Failure {
    fn gone(&self) -> bool {
        self.detail.contains("cannot change to ")
            && self.detail.contains(": No such file or directory")
    }
    fn unreadable(&self, what: &str, path: &str) -> Error {
        let detail = self.detail.trim().chars().take(200).collect::<String>();
        Error::Unavailable(format!("{what} of {path} unreadable: {detail}"))
    }
}
pub(crate) trait Git {
    fn query(&self, path: &str, args: &[&str]) -> std::result::Result<String, Failure>;
}
pub(crate) mod owners;
#[cfg(test)]
mod tests;
pub(crate) fn matches_remote(git: &impl Git, path: &str, name: &str, repo: &str) -> bool {
    matches!(discovery::remote(git,path,name),Ok(discovery::Remote::Github(value)) if value.key()==repo.to_lowercase())
}
