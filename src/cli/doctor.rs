const START_FAILED: u8 = 2;
use crate::{
    domain::doctor::{Check, command},
    external::doctor::{Probes, ask, inspect},
};
use serde_json::{Value, json};
use std::process::ExitCode;

#[derive(clap::Args)]
pub(super) struct Args {
    /// Print structured check results.
    #[arg(long)]
    json: bool,
    /// Ask Claude for suggested changes.
    #[arg(long)]
    ai: bool,
    /// Run only model and tool upgrade checks.
    #[arg(long)]
    advisor: bool,
    /// Run a single health check.
    #[arg(long, value_enum, conflicts_with_all = ["json", "ai", "advisor"])]
    check: Option<Only>,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Only {
    /// Check the Coordinator's producer heartbeats.
    Watchers,
}
impl Args {
    pub(super) fn run(&self) -> ExitCode {
        match self.check {
            Some(Only::Watchers) => watcher_health(),
            None => self.diagnostics(),
        }
    }

    fn diagnostics(&self) -> ExitCode {
        let mut checks = Vec::new();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut ordered = std::collections::BTreeMap::new();
            inspect(Probes::default(), self.advisor, |i, check| {
                ordered.insert(i, check);
                true
            });
            checks.extend(ordered.into_values());
            if self.ai {
                checks.push(ask(&Probes::default(), &checks));
            }
        }));
        if result.is_err() {
            let message = "The doctor failed to start. Check the orch installation.";
            if self.json {
                let error = json!({"error":message,"checks":{},"exit_code":START_FAILED});
                println!("{error}");
            } else {
                eprintln!("{message}");
            }
            return ExitCode::from(START_FAILED);
        }
        let code = u8::from(checks.iter().any(|c| !c.result.ok));
        if self.json {
            let results: Value = checks
                .iter()
                .map(|c| (c.name.clone(), c.result.json()))
                .collect();
            println!("{}", json!({"checks":results,"exit_code":code}));
        } else {
            checks.iter().for_each(print);
        }
        ExitCode::from(code)
    }
}
fn watcher_health() -> ExitCode {
    match crate::external::doctor::watcher_health() {
        Ok(finding) if finding.ok => {
            println!("{}", finding.message);
            ExitCode::SUCCESS
        }
        Ok(finding) => {
            eprintln!(
                "WARNING: Coordinator watcher events may be missing. {}",
                finding.message
            );
            ExitCode::FAILURE
        }
        Err(e) => super::report_error(ExitCode::from(START_FAILED), e),
    }
}

fn print(check: &Check) {
    let mut line = check.line();
    if !check.result.command.is_empty() {
        line.push(' ');
        line.push_str(&command(&check.result.command).replace(char::is_control, " "));
    }
    println!("{line}");
}
