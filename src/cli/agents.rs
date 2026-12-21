use crate::external::agents::listing;
use std::process::ExitCode;
const INPUT_ERROR: u8 = 2;

pub(super) fn run() -> ExitCode {
    match listing::lines() {
        Ok(lines) => {
            println!("{lines}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!(
                "ERROR: herdr agent list failed: {}",
                super::one_line(&error)
            );
            ExitCode::from(INPUT_ERROR)
        }
    }
}

#[derive(clap::Subcommand)]
pub(super) enum Session {
    /// Bind the current Claude session to its watcher destination.
    BindSelf {
        #[arg(long)]
        output: std::path::PathBuf,
    },
    /// Inspect a Claude pane for unfinished input.
    ComposerState { pane: String },
}

impl Session {
    pub(super) fn run(self) -> ExitCode {
        match self {
            Self::BindSelf { output } => match crate::external::watch::bind::bind(&output) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => super::report_error(ExitCode::FAILURE, e),
            },
            Self::ComposerState { pane } => composer(&pane),
        }
    }
}

fn composer(pane: &str) -> ExitCode {
    match crate::external::agents::composer(pane) {
        Ok(Some(text)) if text.is_empty() => {
            println!("empty");
            ExitCode::SUCCESS
        }
        Ok(Some(text)) => {
            println!("typed: {text}");
            ExitCode::FAILURE
        }
        other => {
            if let Err(err) = other {
                eprintln!("{err}");
            }
            println!("unknown");
            ExitCode::from(INPUT_ERROR)
        }
    }
}
