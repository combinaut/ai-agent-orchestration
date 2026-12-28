use super::{JOB, OWN, Process, World, id};
use crate::domain::slots::{Happening, Identity, ProcessId, Processes, Signal};

impl World {
    /// Runs the action once, when a process gets the signal.
    pub(crate) fn on_signal(&self, signal: Signal, action: impl FnOnce(&Self) + 'static) {
        self.on_signal.replace(Some((signal, Box::new(action))));
    }

    pub(crate) fn add_process(&self, pid: u32) {
        self.add_group_member(pid, pid);
    }

    pub(crate) fn add_group_member(&self, group: u32, pid: u32) {
        let process = Process {
            group: id(group),
            start: Some(format!("start-{pid}")),
            ignores_term: false,
            refuses_signals: false,
            ends_on_signal: false,
        };
        self.processes.borrow_mut().insert(id(pid), process);
    }

    pub(crate) fn ignore_term(&self, pid: u32) {
        self.change(pid, |process| process.ignores_term = true);
    }

    pub(crate) fn refuse_signals(&self, pid: u32) {
        self.change(pid, |process| process.refuses_signals = true);
    }

    /// The process ends just before a signal reaches it.
    pub(crate) fn end_on_signal(&self, pid: u32) {
        self.change(pid, |process| process.ends_on_signal = true);
    }

    pub(crate) fn processes_in_group(&self, group: u32) -> bool {
        self.is_group_live(id(group))
    }

    pub(crate) fn set_start(&self, pid: u32, start: Option<&str>) {
        self.change(pid, |process| process.start = start.map(Into::into));
    }

    fn change(&self, pid: u32, change: impl FnOnce(&mut Process)) {
        change(self.processes.borrow_mut().get_mut(&id(pid)).unwrap());
    }

    pub(crate) fn end(&self, pid: u32, code: u8) {
        let ended = self.processes.borrow_mut().remove(&id(pid));
        if ended.is_some() && pid == JOB {
            self.report(Happening::JobEnded(code));
        }
    }

    fn deliver(&self, pid: ProcessId, signal: Signal) {
        let pid = u32::try_from(pid.get()).unwrap();
        let action = self.on_signal.borrow_mut().take_if(|it| it.0 == signal);
        if let Some((_, action)) = action {
            action(self);
        }
        if signal == Signal::Terminate
            && self
                .processes
                .borrow()
                .get(&id(pid))
                .is_none_or(|it| it.ignores_term)
        {
            return;
        }
        self.end(pid, if signal == Signal::Kill { 137 } else { 143 });
    }
}

impl Processes for World {
    fn own_id(&self) -> ProcessId {
        id(OWN)
    }

    fn is_live(&self, pid: ProcessId) -> bool {
        if let Some(action) = self.on_probe.take() {
            action(self);
        }
        self.processes.borrow().contains_key(&pid)
    }

    fn is_group_live(&self, group: ProcessId) -> bool {
        self.processes.borrow().values().any(|it| it.group == group)
    }

    fn identity(&self, pid: ProcessId) -> Option<Identity> {
        let start = self.processes.borrow().get(&pid)?.start.clone()?;
        (!self.unreadable_starts.get()).then(|| Identity {
            start,
            name: "program".into(),
        })
    }

    fn signal(&self, pid: ProcessId, signal: Signal) -> bool {
        if self
            .processes
            .borrow()
            .get(&pid)
            .is_some_and(|it| it.ends_on_signal)
        {
            self.processes.borrow_mut().remove(&pid);
        }
        let refuses = |it: &Process| it.refuses_signals;
        if self.processes.borrow().get(&pid).is_none_or(refuses) {
            return false;
        }
        self.deliver(pid, signal);
        true
    }

    fn signal_group(&self, group: ProcessId, signal: Signal) {
        let members: Vec<_> = {
            let processes = self.processes.borrow();
            let in_group = processes.iter().filter(|(_, it)| it.group == group);
            in_group.map(|(pid, _)| *pid).collect()
        };
        for pid in members {
            self.signal(pid, signal);
        }
    }
}
