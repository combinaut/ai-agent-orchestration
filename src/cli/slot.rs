use std::ffi::OsString;
use std::io::{self, Write};
use std::time::Duration;

use clap::error::ErrorKind;
use clap::{Args, Parser};

use crate::domain::slots::{Note, Request, SlotError, SlotName, Slots, whole_number};
use crate::external::files::{SlotFolder, slot_settings};
use crate::external::machine::{Jobs, Machine};

/// Manage shared slots for heavy jobs.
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
    Stop {
        /// Name of the slot to stop.
        name: OsString,
    },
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
    /// Command and arguments to run in the slot.
    #[arg(last = true, required = true)]
    command: Vec<OsString>,
}

impl TryFrom<Take> for Request {
    type Error = SlotError;
    fn try_from(take: Take) -> Result<Self, SlotError> {
        Ok(Request {
            name: slot_name(&take.name)?,
            note: Note::new(&take.note.to_string_lossy()),
            wait: whole_number(&take.wait_max)
                .map(|seconds| Duration::from_secs(seconds.into()))
                .ok_or(SlotError::InvalidWait)?,
            command: take.command,
        })
    }
}

fn slot_name(text: &OsString) -> Result<SlotName, SlotError> {
    text.to_str().ok_or(SlotError::InvalidName)?.parse()
}

/// Returns the exit status of the job, or zero.
pub(super) fn run(args: Vec<OsString>) -> Result<u8, SlotError> {
    let name = super::entry::command_name("heavy-slot", "orch slot");
    let command = match SlotCommand::try_parse_from([OsString::from(name)].into_iter().chain(args))
    {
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
    dispatch(command, &slots)
}

fn dispatch(command: SlotCommand, slots: &Slots<'_, Machine, Machine>) -> Result<u8, SlotError> {
    match command {
        SlotCommand::Take(args) => return take(slots, &Request::try_from(args)?),
        SlotCommand::Count => print(format_args!("{}\n", slots.count()?)),
        SlotCommand::Prune => {
            slots.count()?;
        }
        SlotCommand::List => print_list(slots.list()?),
        SlotCommand::Stop { name } => stop(slots, &slot_name(&name)?)?,
    }
    Ok(0)
}

fn take(slots: &Slots<'_, Machine, Machine>, request: &Request) -> Result<u8, SlotError> {
    let jobs = Jobs::new().map_err(|error| SlotError::CannotWatch(error.to_string()))?;
    slots.take(request, &jobs, |warning| eprintln!("{warning}"))
}

fn print_list(lines: Vec<String>) {
    for line in lines {
        print(format_args!("{line}\n"));
    }
}

fn stop(slots: &Slots<'_, Machine, Machine>, name: &SlotName) -> Result<(), SlotError> {
    slots.stop(name, |step| {
        print(format_args!("heavy-slot: stop {name}: {step}\n"));
    })
}

/// A reader that closed the pipe does not stop the command.
fn print(text: impl std::fmt::Display) {
    let _ = write!(io::stdout(), "{text}");
}

#[test]
fn decimal_wait_and_note_usage() {
    let SlotCommand::Take(take) =
        SlotCommand::try_parse_from(["slot", "take", "a-job", "--wait-max", "008", "--", "true"])
            .unwrap()
    else {
        panic!()
    };
    assert_eq!(
        Request::try_from(take).unwrap().wait,
        Duration::from_secs(8)
    );
    assert!(SlotError::Usage.to_string().contains("--note"));
}
