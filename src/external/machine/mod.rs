use rustix::io::Errno;
use rustix::process::{Pid, test_kill_process, test_kill_process_group};

use crate::domain::slots::{ProcessId, Processes};

/// The processes of this machine, as the kernel reports them.
pub(crate) struct Machine;

impl Processes for Machine {
    fn is_live(&self, pid: ProcessId) -> bool {
        kernel_id(pid).is_some_and(|pid| test_kill_process(pid) != Err(Errno::SRCH))
    }

    fn is_group_live(&self, group: ProcessId) -> bool {
        kernel_id(group).is_some_and(|group| test_kill_process_group(group) != Err(Errno::SRCH))
    }
}

fn kernel_id(pid: ProcessId) -> Option<Pid> {
    Pid::from_raw(pid.get())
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
}
