pub(crate) mod agents;
pub(crate) mod doctor;
pub(crate) mod guard;
pub(crate) mod inbox;
pub(crate) mod json;
pub(crate) mod legacy;
pub(crate) mod open_work;
pub(crate) mod pr_tabs;
pub(crate) mod pressure;
pub(crate) mod questions;
pub(crate) mod reviews;
pub(crate) mod settings;
pub(crate) mod setup;
pub(crate) mod slots;
pub(crate) mod statusline;
pub mod todo;
pub(crate) mod update;
pub(crate) mod usage;

pub(crate) fn normalize_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
#[cfg(feature = "remote")]
pub(crate) mod remote;
