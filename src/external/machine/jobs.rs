use std::ffi::OsString;
use std::io;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::Duration;

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::domain::slots::{Happening, Interrupt, JobRunner, ProcessId};

/// Runs one job and puts its end and the caught signals in one queue.
pub(crate) struct Jobs {
    children: SyncSender<Child>,
    happenings: Receiver<Happening>,
}

impl Jobs {
    /// Catches HUP, INT and TERM from here on.
    pub(crate) fn new() -> io::Result<Self> {
        let (sender, happenings) = sync_channel(16);
        let (children, started) = sync_channel::<Child>(1);

        let mut signals = Signals::new([SIGHUP, SIGINT, SIGTERM])?;
        let interrupts = sender.clone();
        thread::Builder::new().spawn(move || {
            for signal in signals.forever() {
                let interrupt = match signal {
                    SIGHUP => Interrupt::Hangup,
                    SIGINT => Interrupt::Keyboard,
                    _ => Interrupt::Terminate,
                };
                if interrupts.send(Happening::Interrupted(interrupt)).is_err() {
                    return;
                }
            }
        })?;
        thread::Builder::new().spawn(move || {
            for mut child in started {
                let code = child.wait().map_or(1, exit_code);
                if sender.send(Happening::JobEnded(code)).is_err() {
                    return;
                }
            }
        })?;
        Ok(Self {
            children,
            happenings,
        })
    }
}

fn exit_code(status: std::process::ExitStatus) -> u8 {
    let code = status
        .code()
        .or_else(|| status.signal().map(|signal| 128 + signal));
    code.and_then(|code| u8::try_from(code).ok()).unwrap_or(1)
}

impl JobRunner for Jobs {
    fn start(&self, command: &[OsString]) -> io::Result<ProcessId> {
        let (program, args) = command.split_first().ok_or(io::ErrorKind::InvalidInput)?;
        let child = Command::new(program).args(args).process_group(0).spawn()?;
        let pid = ProcessId::new(child.id()).ok_or(io::ErrorKind::InvalidData)?;
        self.children
            .send(child)
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        Ok(pid)
    }

    fn next(&self, limit: Duration) -> Option<Happening> {
        self.happenings.recv_timeout(limit).ok()
    }
}
