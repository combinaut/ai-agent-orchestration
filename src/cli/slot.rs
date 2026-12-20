use std::ffi::OsString;
use std::io::{self, Write};
use std::time::Duration;

use clap::error::ErrorKind;
use clap::{Args, Parser};

use crate::domain::slots::{Note, Request, SlotError, SlotName, Slots, StopStep, whole_number};
use crate::external::files::{SlotFolder, slot_settings};
use crate::external::machine::{Jobs, Machine};

#[derive(Parser)]
#[command(name = "orch slot", args_override_self = true)]
enum SlotCommand {
    /// Runs a command in a free place and waits for one when all are taken
    Take(Take),
    /// Removes dead slots and prints the number in use
    Count,
    /// Shows every slot with its pid, age, note and state
    List,
    /// Removes dead slots
    Prune,
    /// Ends the job of a slot
    Stop { name: OsString },
}

#[derive(Args)]
struct Take {
    /// <architect>-<job>
    name: OsString,
    /// Longest wait for a free place, in seconds
    #[arg(long, default_value = "1800", allow_hyphen_values = true)]
    wait_max: String,
    /// What the job is, shown in list and events
    #[arg(long, default_value = "", allow_hyphen_values = true)]
    note: OsString,
    #[arg(last = true, required = true)]
    command: Vec<OsString>,
}

impl Take {
    fn request(self) -> Result<Request, SlotError> {
        Ok(Request {
            name: slot_name(&self.name)?,
            note: Note::new(&self.note.to_string_lossy()),
            wait: whole_number(&self.wait_max)
                .map(|seconds| Duration::from_secs(seconds.into()))
                .ok_or(SlotError::InvalidWait)?,
            command: self.command,
        })
    }
}

fn slot_name(text: &OsString) -> Result<SlotName, SlotError> {
    text.to_str().ok_or(SlotError::InvalidName)?.parse()
}

/// Returns the exit status of the job, or zero.
pub(super) fn run(args: Vec<OsString>) -> Result<u8, SlotError> {
    let command =
        match SlotCommand::try_parse_from([OsString::from("orch slot")].into_iter().chain(args)) {
            Ok(command) => command,
            Err(help) if help.kind() == ErrorKind::DisplayHelp => {
                print(help);
                return Ok(0);
            }
            Err(_) => return Err(SlotError::Usage),
        };
    let (settings, warning) = slot_settings::load()?;
    if let Some(warning) = warning {
        eprintln!("{warning}");
    }
    let files = SlotFolder::new(settings.dir.clone());
    let slots = Slots {
        files: &files,
        processes: &Machine,
        clock: &Machine,
        settings: &settings,
    };
    match command {
        SlotCommand::Take(take) => {
            let request = take.request()?;
            let jobs = Jobs::new().map_err(|error| SlotError::CannotWatch(error.to_string()))?;
            return slots.take(&request, &jobs, |warning| eprintln!("{warning}"));
        }
        SlotCommand::Count => print(format_args!("{}\n", slots.count()?)),
        SlotCommand::Prune => {
            slots.count()?;
        }
        SlotCommand::List => {
            for line in slots.list()? {
                print(format_args!("{line}\n"));
            }
        }
        SlotCommand::Stop { name } => {
            let name = slot_name(&name)?;
            slots.stop(&name, |step: StopStep| {
                print(format_args!("heavy-slot: stop {name}: {step}\n"));
            })?;
        }
    }
    Ok(0)
}

/// A reader that closed the pipe does not stop the command.
fn print(text: impl std::fmt::Display) {
    let _ = write!(io::stdout(), "{text}");
}
