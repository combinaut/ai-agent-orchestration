mod jobs;

use std::thread;
use std::time::{Duration, SystemTime};

use rustix::io::Errno;
use rustix::process::{self, Pid};

use crate::domain::slots::{Clock, Identity, ProcessId, Processes, Signal};

pub(crate) use jobs::{Jobs, exec_job};

/// This machine's clock and processes.
pub(crate) struct Machine;

impl Clock for Machine {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn sleep(&self, time: Duration) {
        thread::sleep(time);
    }

    fn jitter(&self, limit: u64) -> u64 {
        fastrand::u64(0..limit.max(1))
    }
}

impl Processes for Machine {
    fn own_id(&self) -> ProcessId {
        ProcessId::own()
    }

    fn is_live(&self, pid: ProcessId) -> bool {
        kernel_id(pid).is_some_and(|pid| process::test_kill_process(pid) != Err(Errno::SRCH))
    }

    fn is_group_live(&self, group: ProcessId) -> bool {
        kernel_id(group)
            .is_some_and(|group| process::test_kill_process_group(group) != Err(Errno::SRCH))
    }

    fn identity(&self, pid: ProcessId) -> Option<Identity> {
        identity(pid)
    }

    fn signal(&self, pid: ProcessId, signal: Signal) -> bool {
        kernel_id(pid).is_some_and(|pid| process::kill_process(pid, signal.into()).is_ok())
    }

    fn signal_group(&self, group: ProcessId, signal: Signal) {
        // The caller checks whether the group is gone.
        let _ = kernel_id(group).map(|group| process::kill_process_group(group, signal.into()));
    }
}

fn kernel_id(pid: ProcessId) -> Option<Pid> {
    Pid::from_raw(pid.get())
}

impl From<Signal> for process::Signal {
    fn from(signal: Signal) -> Self {
        match signal {
            Signal::Terminate => Self::TERM,
            Signal::Kill => Self::KILL,
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn started_ms(pid: ProcessId) -> Option<u64> {
    let info = proc_pidinfo::proc_pidinfo::<proc_pidinfo::ProcBSDInfo>(proc_pidinfo::Pid(
        pid.get().unsigned_abs(),
    ))
    .ok()??;
    info.pbi_start_tvsec
        .checked_mul(1000)?
        .checked_add(info.pbi_start_tvusec / 1000)
}

#[cfg(target_os = "linux")]
pub(crate) fn started_ms(pid: ProcessId) -> Option<u64> {
    let ticks = identity(pid)?.start.parse::<u64>().ok()?;
    let stat = std::fs::read_to_string("/proc/stat").ok()?;
    let boot = stat
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .parse::<u64>()
        .ok()?;
    let hz = rustix::param::clock_ticks_per_second();
    boot.checked_mul(1000)?
        .checked_add(ticks.checked_mul(1000)?.checked_div(hz)?)
}

#[cfg(target_os = "macos")]
fn identity(pid: ProcessId) -> Option<Identity> {
    use proc_pidinfo::{ProcBSDInfo, proc_pidinfo};

    let pid = proc_pidinfo::Pid(pid.get().unsigned_abs());
    let info = proc_pidinfo::<ProcBSDInfo>(pid).ok()??;
    let name = if info.pbi_name[0] == 0 {
        text(info.pbi_comm.iter().map(|byte| byte.to_ne_bytes()[0]))
    } else {
        text(info.pbi_name.iter().map(|byte| byte.to_ne_bytes()[0]))
    };
    Some(Identity {
        start: format!("{}.{:06}", info.pbi_start_tvsec, info.pbi_start_tvusec),
        name,
    })
}

#[cfg(target_os = "macos")]
fn text(bytes: impl Iterator<Item = u8>) -> String {
    let bytes: Vec<u8> = bytes.take_while(|byte| *byte != 0).collect();
    one_line(&String::from_utf8_lossy(&bytes))
}

#[cfg(target_os = "linux")]
fn identity(pid: ProcessId) -> Option<Identity> {
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let stat = String::from_utf8_lossy(&stat);
    // The name can hold spaces and brackets; the last bracket ends it.
    let (head, fields) = stat.rsplit_once(") ")?;
    Some(Identity {
        start: fields.split_whitespace().nth(19)?.to_owned(),
        name: one_line(head.split_once('(')?.1),
    })
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_process_is_not_live() {
        let live = |id| Machine.is_live(ProcessId::new(id).unwrap());
        assert!(live(std::process::id()));
        assert!(live(1), "a process this user may not signal is live");
        assert!(!live(999_999_999));
    }

    #[test]
    fn identity_stays_the_same_for_one_process() {
        let first = Machine.identity(Machine.own_id()).unwrap();
        assert_eq!(Machine.identity(Machine.own_id()), Some(first));
        assert_eq!(Machine.identity(ProcessId::new(999_999_999).unwrap()), None);
    }

    #[test]
    fn jitter_stays_below_its_limit() {
        fastrand::seed(0);
        assert!((0..100).all(|_| Machine.jitter(6) < 6));
        assert!((0..100).all(|_| Machine.jitter(1) == 0));
    }

    #[test]
    fn jitter_with_zero_limit_is_zero() {
        assert_eq!(Machine.jitter(0), 0);
    }
}
