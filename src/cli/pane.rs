use crate::{
    domain::agents::{Error, Result},
    external::{
        agents::{Client, pane, title},
        settings,
    },
    paths::Paths,
};
#[derive(clap::Subcommand)]
pub(super) enum Pane {
    /// Mark and close a pane.
    Close { pane: String },
    /// Set the terminal title.
    Title { pane: String, title: String },
}

pub(super) fn run(action: &Pane) -> Result<()> {
    let values = settings::values()?;
    let client = Client::new(&values, None);
    let paths = Paths::from_env().map_err(|e| Error::Message(e.to_string()))?;
    match action {
        Pane::Close { pane } => pane::close(&client, pane, &values, paths.claude.home()),
        Pane::Title { pane, title } => title::set(&client, pane, title),
    }
}
