use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
};
use std::ffi::OsString;
use std::io::{self, IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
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
    sender: SyncSender<Happening>,
    happenings: Receiver<Happening>,
}

impl Jobs {
    /// Catches HUP, INT and TERM unless ignored at entry.
    pub(crate) fn new() -> io::Result<Self> {
        let (sender, happenings) = sync_channel(16);

        let watched = [SIGHUP, SIGINT, SIGTERM]
            .into_iter()
            .filter(|signal| !crumbkit_signal::is_ignored(*signal));
        let mut signals = Signals::new(watched)?;
        let interrupts = sender.clone();
        thread::Builder::new().spawn(move || forward_signals(&mut signals, &interrupts))?;
        Ok(Self { sender, happenings })
    }
}

fn forward_signals(signals: &mut Signals, interrupts: &SyncSender<Happening>) {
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
}

fn exit_code(status: std::process::ExitStatus) -> u8 {
    let code = status
        .code()
        .or_else(|| status.signal().map(|signal| 128 + signal));
    code.and_then(|code| u8::try_from(code).ok()).unwrap_or(1)
}

// The parent's only message releases exec and restores the original stdin.
fn send_stdin(socket: &UnixStream) -> io::Result<()> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let stdin = io::stdin();
    let descriptors = [stdin.as_fd()];
    let mut control = SendAncillaryBuffer::new(&mut space);
    control.push(SendAncillaryMessage::ScmRights(&descriptors));
    sendmsg(
        socket,
        &[IoSlice::new(b"+")],
        &mut control,
        SendFlags::empty(),
    )?;
    Ok(())
}

fn await_permit() -> io::Result<()> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    recvmsg(
        io::stdin(),
        &mut [IoSliceMut::new(&mut [0])],
        &mut control,
        RecvFlags::empty(),
    )?;
    if let Some(RecvAncillaryMessage::ScmRights(mut fds)) = control.drain().next()
        && let Some(stdin) = fds.next()
    {
        rustix::stdio::dup2_stdin(stdin)?;
        return Ok(());
    }
    Err(io::ErrorKind::UnexpectedEof.into())
}

pub(crate) fn exec_job(command: &[OsString]) -> u8 {
    let Some((program, args)) = command.split_first() else {
        return 126;
    };
    if await_permit().is_err() {
        return 126;
    }
    let error = Command::new(program).args(args).exec();
    eprintln!("heavy-slot: cannot run {}: {error}", program.display());
    if error.kind() == io::ErrorKind::NotFound {
        127
    } else {
        126
    }
}

impl JobRunner for Jobs {
    type Gate = (Child, UnixStream);

    fn start(&self, command: &[OsString]) -> io::Result<(ProcessId, Self::Gate)> {
        let (parent, child_end) = UnixStream::pair()?;
        let child = Command::new(std::env::current_exe()?)
            .arg("__slot-exec")
            .args(command)
            .stdin(OwnedFd::from(child_end))
            .process_group(0)
            .spawn()?;
        let pid = ProcessId::new(child.id()).ok_or(io::ErrorKind::InvalidData)?;
        Ok((pid, (child, parent)))
    }

    fn cancel(&self, (mut child, socket): Self::Gate) -> io::Result<()> {
        drop(socket);
        child.wait()?;
        Ok(())
    }

    fn permit(&self, (mut child, socket): Self::Gate) -> io::Result<()> {
        let sender = self.sender.clone();
        thread::Builder::new().spawn(move || {
            let code = child.wait().map_or(1, exit_code);
            let _ = sender.send(Happening::JobEnded(code));
        })?;
        send_stdin(&socket)
    }

    fn waiting(&self) {
        eprintln!("heavy-slot: waiting for a slot");
    }

    fn next(&self, limit: Duration) -> Option<Happening> {
        self.happenings.recv_timeout(limit).ok()
    }
}
