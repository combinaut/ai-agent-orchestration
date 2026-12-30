pub(crate) mod architect;
pub(crate) mod close;
pub(crate) mod coordinator;
pub(crate) mod family;
pub(crate) mod first_run;
pub(crate) mod initiative;
pub(crate) mod label;
pub(crate) mod name_format;
pub mod providers;
pub(crate) mod recycle;
pub(crate) mod signals;
pub(crate) mod start;
use serde_json::Value;
use std::io;

pub(crate) type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("{0}")]
    Recovery(String),
    #[error("{0}")]
    Unavailable(&'static str),
    #[error("refused: {0}")]
    Refused(String),
    #[error("{0}")]
    Usage(&'static str),
    #[error("{0}")]
    Argument(String),
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{0}")]
    Message(String),
    #[error("{message}")]
    Herdr {
        code: Option<String>,
        message: String,
    },
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Settings(#[from] crate::SettingsError),
    #[error("cannot write {0} (sandbox?); run this command escalated")]
    Denied(std::path::PathBuf),
}
impl Error {
    pub(crate) fn herdr_code(&self, expected: &str) -> bool {
        matches!(self, Self::Herdr { code: Some(code), .. } if code == expected)
    }

    pub(crate) fn status(&self) -> u8 {
        match self {
            Self::Refused(_) => 3,
            Self::Recovery(_) => 4,
            Self::Unavailable(_) => 69,
            Self::Denied(_) => 73,
            Self::Usage(_) | Self::Argument(_) | Self::Settings(_) => 2,
            _ => 1,
        }
    }
}

pub(crate) trait Herdr {
    fn name_format(&self) -> name_format::NameFormat {
        name_format::NameFormat::default()
    }
    fn run(&self, args: &[String]) -> Result<()>;
    fn query(&self, args: &[&str]) -> Result<Value>;
}
mod colors;
mod order;
pub(crate) mod sidebar;
pub(crate) mod tags;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
pub(crate) struct Snapshot {
    pub workspaces: Vec<Space>,
    pub panes: Vec<Value>,
    #[serde(default)]
    pub agents: Vec<Value>,
    #[serde(default)]
    pub tabs: Vec<Value>,
}
#[derive(Deserialize)]
pub(crate) struct Space {
    pub workspace_id: String,
    pub label: Option<String>,
    pub worktree: Option<Tree>,
    #[serde(default)]
    pub tokens: Value,
}
#[derive(Deserialize)]
pub(crate) struct Tree {
    pub is_linked_worktree: bool,
    pub repo_key: String,
    pub checkout_path: Option<String>,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct Groups {
    pub order: Vec<String>,
    pub pinned: Vec<String>,
    pub owners: BTreeMap<String, String>,
    pub options: BTreeMap<String, Value>,
    pub colors: BTreeMap<String, String>,
    pub chosen_colors: Option<BTreeSet<String>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: tags::Tags,
}
pub(crate) fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

mod activity;
mod options;
pub(crate) use activity::Activity;
pub(crate) use colors::{COORDINATOR_BAND, SWATCHES};
pub(crate) use options::Options;
pub(crate) mod composer;
