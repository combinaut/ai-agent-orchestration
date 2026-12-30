pub(crate) mod questions;
pub(crate) mod quota;
mod readings;
pub(crate) mod settings;
pub(crate) mod setup;
pub(crate) mod sidebar;
mod theme;
pub(crate) mod todo;
pub(crate) mod update;
pub(crate) mod usage;
mod widgets;
mod window;

#[cfg(all(test, feature = "remote"))]
pub(crate) mod remote;
