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
    /// Serve the remote app to paired devices and manage them.
    #[cfg(feature = "remote")]
    Remote(super::remote::Options),
    /// Open Herdr with the Coordinator ready for a goal.
    Start,
    /// Read watcher alerts with a private persistent cursor.
    ReadAlerts {
        /// Directory containing watcher state and alert history.
        #[arg(long)]
        state_dir: std::path::PathBuf,
        /// Path to the persistent cursor file.
        #[arg(long)]
        cursor: std::path::PathBuf,
        /// Seconds before a producer heartbeat is treated as stale.
        #[arg(long, default_value_t = 900)]
        stale_after: u64,
        /// Read available alerts once and exit.
        #[arg(long)]
        once: bool,
        /// Watcher modes to read alerts from.
        #[arg(long,num_args=1..,value_parser=crate::external::watch::reader::MODES)]
        modes: Vec<String>,
    },
    /// Validate the handoff against a live session and its initiative page.
    InitiativeCheck {
        /// Path to the handoff file.
        #[arg(long)]
        handoff: std::path::PathBuf,
        /// Architect name to validate.
        #[arg(long)]
        architect: String,
    },
    /// Bind the current Claude session to its watcher destination.
    BindSelf {
        /// Path to write the binding JSON file.
        #[arg(long)]
        output: std::path::PathBuf,
    },
    /// Inspect a Claude pane for unfinished input.
    ComposerState {
        /// Target pane ID.
        pane: String,
    },
    /// Enable Remote Control in an idle Claude architect pane.
    RepairRemoteControl {
        /// Target pane ID.
        pane: String,
    },
}

impl Session {
    pub(super) fn run(self) -> ExitCode {
        match self {
            #[cfg(feature = "remote")]
            Self::Remote(options) => super::panel(options.run()),
            Self::Start => super::status("orch start", crate::external::agents::coordinator::run()),
            Self::ReadAlerts {
                state_dir,
                cursor,
                stale_after,
                once,
                modes,
            } => match crate::external::watch::reader::run(
                &state_dir,
                &cursor,
                stale_after,
                once,
                &modes,
            ) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => super::report_error(ExitCode::from(e.status()), e),
            },
            Self::InitiativeCheck { handoff, architect } => check(&handoff, &architect),
            Self::BindSelf { output } => match crate::external::watch::bind::bind(&output) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => super::report_error(ExitCode::FAILURE, e),
            },
            Self::ComposerState { pane } => composer(&pane),
            Self::RepairRemoteControl { pane } => super::status(
                "orch repair-remote-control",
                crate::external::agents::repair(&pane),
            ),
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

fn check(path: &std::path::Path, name: &str) -> ExitCode {
    use crate::external::agents::initiative;
    match initiative::check(path, name) {
        Ok(page) => {
            println!("OK {page}");
            ExitCode::SUCCESS
        }
        Err(initiative::Failure::Usage(message)) => {
            eprintln!("{message}");
            ExitCode::from(INPUT_ERROR)
        }
        Err(initiative::Failure::Refused(message)) => {
            println!("REFUSE: {message}");
            ExitCode::FAILURE
        }
    }
}
