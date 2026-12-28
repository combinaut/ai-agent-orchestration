mod controls;
mod fixes;
mod hint;
mod input;
mod result;
#[cfg(test)]
mod tests;
mod view;
use super::{App, Error, Page, Result};
use crate::{
    domain::doctor::{Change, Check},
    external::doctor::{self, batch},
};
use std::{
    process::Child,
    sync::mpsc::{Receiver, TryRecvError, sync_channel},
    thread,
};
#[derive(Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Overview,
    Advice,
    Preview,
    Result,
    Log,
}
#[derive(Default)]
pub(super) struct Panel {
    mode: Mode,
    plan: fixes::Plan,
    report: Vec<result::Step>,
    scroll: u16,
    page_height: u16,
    selected_top: u16,
    index: usize,
    selection: input::Selection,
    checks: Vec<Check>,
    advice: String,
    log: Option<String>,
    probes: doctor::Probes,
    job: Option<Receiver<Check>>,
    process: Option<Child>,
    status: Option<batch::Status>,
    ai: bool,
    asking: bool,
    pub(super) live: bool,
}
fn name(raw: &str) -> String {
    let mut chars = raw.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    first.to_uppercase().chain(chars).collect()
}

impl Panel {
    fn enter(&mut self, mode: Mode) {
        self.mode = mode;
        self.plan.armed = false;
        self.scroll = 0;
        self.selected_top = u16::MAX;
        if self.mode == Mode::Overview && self.index == 0 {
            self.index = usize::from(!self.checks.is_empty());
        }
    }
    pub(super) fn detail_open(&self) -> bool {
        self.mode != Mode::Overview
    }
    pub(super) fn open(&mut self) {
        self.enter(Mode::Overview);
        self.poll();
        if !self.live || self.job.is_some() || self.process.is_some() {
            return;
        }
        self.index = 0;
        self.selection = input::Selection::First;
        self.checks.clear();
        self.advice.clear();
        self.ai = doctor::ai_enabled();
        self.start(false);
    }
    fn start(&mut self, ask: bool) {
        let (send, recv) = sync_channel(18);
        self.job = Some(recv);
        self.asking = ask;
        let checks = self.checks.clone();
        let probes = self.probes.clone();
        thread::spawn(move || {
            if ask {
                let _ = send.send(doctor::ask(&probes, &checks));
            } else {
                doctor::inspect(probes, false, |_, check| send.send(check).is_ok());
            }
        });
    }
    fn poll(&mut self) -> bool {
        let mut changed = self.read_status();
        while let Some(job) = &self.job {
            match job.try_recv() {
                Ok(check) if self.asking => {
                    self.advice = check.result.message;
                    self.enter(Mode::Advice);
                }
                Ok(check) => {
                    self.insert_check(check);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.job = None,
            }
            changed = true;
        }
        if let Some(status) = self.process.as_mut().and_then(|p| p.try_wait().transpose()) {
            self.process = None;
            self.recheck_if_idle();
            self.log = Some(batch::log());
            self.read_status();
            self.status = None;
            self.fail_pending(&match status {
                Ok(s) => format!("No result reported ({s})."),
                Err(e) => format!("Cannot read fix status: {e}"),
            });
            changed = true;
        }
        changed
    }
    fn insert_check(&mut self, check: Check) {
        let rank = |c: &Check| (c.result.ok, !fixes::Plan::can_fix(c));
        let position = self.checks.partition_point(|c| rank(c) <= rank(&check));
        self.checks.insert(position, check);
        self.index = if self.selection == input::Selection::User {
            self.index + usize::from(position < self.index)
        } else {
            1
        };
    }
    fn recheck_if_idle(&mut self) {
        if self.live && self.process.is_none() {
            self.start(false);
        }
    }
    fn has_log(&self) -> bool {
        !self.report.is_empty()
            || self.log.as_ref().is_some_and(|s| !s.is_empty())
            || self.process.is_some()
    }
    fn idle(&self) -> bool {
        self.job.is_none() && self.process.is_none()
    }
    fn problems(&self) -> usize {
        self.checks.iter().take_while(|c| !c.result.ok).count()
    }
    pub(super) fn fix_available(&self, i: usize) -> bool {
        if !self.idle() {
            return false;
        }
        let count = self.problems();
        if i == 0 {
            self.checks.iter().take(count).any(fixes::Plan::can_fix)
        } else {
            i <= count && self.checks.get(i - 1).is_some_and(fixes::Plan::can_fix)
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Button {
    Select(usize),
    Fix(usize),
    Run,
    Cancel,
}

impl App {
    pub(super) fn doctor_open(&self) -> bool {
        self.page == Page::Doctor && self.query.is_none()
    }
    pub(in crate::tui) fn poll_doctor(&mut self) -> bool {
        if !self.doctor.live {
            return false;
        }
        let changed = self.doctor.poll();
        if !self.doctor_open() {
            return false;
        }
        if self.doctor.log.is_none() && !self.doctor.report.is_empty() {
            return changed;
        }
        let log = Some(batch::log());
        if log == self.doctor.log {
            return changed;
        }
        self.doctor.log = log;
        true
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.probes.close();
    }
}
