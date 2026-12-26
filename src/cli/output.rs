use super::{Cli, CommandFactory, Display, ExitCode};
pub(super) fn status(name: &str, result: crate::domain::agents::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{name}: {e}");
            ExitCode::from(e.status())
        }
    }
}
pub(super) fn trailing(args: &[String], run: fn(&[String]) -> ExitCode) -> ExitCode {
    // Clap consumes a leading separator even for trailing arguments.
    if std::env::args_os().nth(2).is_some_and(|arg| arg == "--") {
        return match super::entry::utf8_args(2) {
            Ok(raw) => run(&raw),
            Err(code) => code,
        };
    }
    run(args)
}

pub(super) fn report_error(code: ExitCode, error: impl Display) -> ExitCode {
    eprintln!("orch: {error}");
    code
}

pub(super) fn popup(page: Option<crate::tui::settings::Page>) -> ExitCode {
    match crate::external::settings::popup::FileStore::open() {
        Ok((store, draft)) => crate::tui::settings::run(Box::new(store), draft, page),
        Err(error) => report_error(ExitCode::from(crate::SettingsError::STATUS), error),
    }
}
pub(super) fn ask(args: &[String]) -> ExitCode {
    let usage = || {
        crate::external::questions::Error::Usage
            .to_string()
            .replace(
                "ask-user-question",
                super::entry::command_name("ask-user-question", "orch ask"),
            )
    };
    if matches!(args, [flag] if matches!(flag.as_str(), "-h" | "--help")) {
        println!("{}", usage());
        return ExitCode::SUCCESS;
    }
    if let Some(status) = moving() {
        return status;
    }
    match crate::external::questions::ask(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            if matches!(err, crate::external::questions::Error::Usage) {
                eprintln!("{}", usage());
            } else {
                eprintln!("{err}");
            }
            ExitCode::from(err.status())
        }
    }
}
pub(super) fn panel(result: std::io::Result<ExitCode>) -> ExitCode {
    result.unwrap_or_else(|e| report_error(ExitCode::FAILURE, e))
}
pub(super) fn open(name: &str) -> ExitCode {
    panel(crate::external::popup::open(name).map(|()| ExitCode::SUCCESS))
}
pub(super) fn interactive() -> bool {
    use std::io::{self, IsTerminal};
    io::stdin().is_terminal() && io::stdout().is_terminal()
}
pub(super) fn one_line(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_control() {
                c.escape_default().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}
fn is_sweep() -> bool {
    std::env::args_os().next().is_some_and(|program| {
        std::path::Path::new(&program)
            .file_name()
            .is_some_and(|name| name == "orch-sweep")
    }) || Cli::command()
        .ignore_errors(true)
        .try_get_matches()
        .is_ok_and(|m| m.subcommand_name() == Some("sweep"))
}

pub(super) fn sweep_error(text: &str) -> ExitCode {
    let usage = text.split_whitespace().collect::<Vec<_>>().join(" ");
    report_error(ExitCode::FAILURE, one_line(&usage))
}

pub(super) fn parse_error(error: &clap::Error) -> ExitCode {
    if error.use_stderr() && is_sweep() {
        return sweep_error(&error.to_string());
    }
    if let Err(source) = error.print() {
        return report_error(ExitCode::FAILURE, source);
    }
    ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(1))
}
use super::{OsString, slot};
#[derive(clap::Subcommand)]
pub(super) enum Popup {
    /// Check for or install an orch release.
    Update {
        /// Preview the update screen with sample data.
        #[arg(long)]
        demo: bool,
    },
    /// Answer a Markdown question.
    Questions {
        /// Path to the Markdown question.
        path: std::path::PathBuf,
    },
    /// Edit global settings.
    Settings(super::settings::PopupArgs),
}
pub(super) fn slot_status(args: Vec<OsString>) -> ExitCode {
    match slot::run(args) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            let command = super::entry::command_name("heavy-slot", "orch slot");
            eprintln!(
                "{}",
                error
                    .to_string()
                    .replacen("usage: heavy-slot", &format!("usage: {command}"), 1)
            );
            ExitCode::from(error.exit_code())
        }
    }
}
impl Popup {
    pub(super) fn run(self) -> ExitCode {
        match self {
            Self::Update { demo } => panel(crate::tui::update::run(demo)),
            Self::Questions { path } => crate::tui::questions::run(&path),
            Self::Settings(args) => args.run(),
        }
    }
}

pub(super) fn fence(command: &super::Command) -> Option<ExitCode> {
    use super::Command;
    if matches!(
        command,
        Command::Signal(_)
            | Command::Todo(_)
            | Command::OpenWork(_)
            | Command::Popup {
                page: super::Popup::Questions { .. }
            }
            | Command::QuestionFinish { .. }
    ) {
        return moving();
    }
    None
}

fn moving() -> Option<ExitCode> {
    let paths = crate::paths::Paths::from_env().ok()?;
    let journal = paths.orch.setup().join("journal");
    (journal.join("services").is_file() && !journal.join("complete").is_file()).then(|| {
        report_error(
            ExitCode::from(super::CANNOT_CREATE),
            "Orchestration data is moving. Run orch setup to finish.",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_keeps_command_status() {
        let status = report_error(ExitCode::from(73), "cannot create file");
        assert_eq!(status, ExitCode::from(73));
    }
}
