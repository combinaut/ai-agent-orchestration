#[cfg(test)]
mod tests;
mod view;
use super::{App, Error, Result, Tab};
use crate::{
    domain::doctor::{Change, Check},
    external::doctor::{self, batch},
    tui::widgets::step,
};
use crossterm::event::KeyCode as Key;
use std::{
    process::Child,
    sync::mpsc::{Receiver, TryRecvError, sync_channel},
    thread,
};
#[derive(Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Overview,
    Models,
    Preview,
    Log,
}
#[derive(Default)]
pub(super) struct Panel {
    mode: Mode,
    scroll: u16,
    index: usize,
    checks: Vec<Check>,
    advice: String,
    log: String,
    probes: doctor::Probes,
    job: Option<Receiver<Check>>,
    process: Option<Child>,
    ai: bool,
    asking: bool,
    pub(super) live: bool,
}
impl Panel {
    fn changes(&self) -> impl Iterator<Item = &Change> {
        self.checks.iter().flat_map(|c| &c.result.changes)
    }
    fn commands(&self) -> impl Iterator<Item = &[String]> {
        self.checks
            .iter()
            .map(|c| c.result.command.as_slice())
            .filter(|args| !args.is_empty())
    }
    fn enter(&mut self, mode: Mode) {
        self.mode = mode;
        self.scroll = 0;
        self.index = 0;
    }
    pub(super) fn open(&mut self) {
        self.enter(Mode::Overview);
        self.poll();
        if !self.live || self.job.is_some() || self.process.is_some() {
            return;
        }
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
                doctor::inspect(probes, false, |check| send.send(check).is_ok());
            }
        });
    }
    fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Some(job) = &self.job {
            match job.try_recv() {
                Ok(check) if self.asking => self.advice = check.result.message,
                Ok(check) => self.checks.push(check),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.job = None,
            }
            changed = true;
        }
        if self
            .process
            .as_mut()
            .is_some_and(|p| p.try_wait().ok().flatten().is_some())
        {
            self.process = None;
            changed = true;
        }
        changed
    }
    fn update(&mut self) -> Result<()> {
        let commands = self.commands().collect::<Vec<_>>();
        let result = batch::start(&commands);
        self.enter(Mode::Overview);
        self.process = Some(result.map_err(|e| Error(e.to_string()))?);
        for c in &mut self.checks {
            c.result.command.clear();
        }
        self.enter(Mode::Log);
        Ok(())
    }
    fn action(&mut self, key: Key) -> Result<bool> {
        match key {
            Key::Esc if self.mode != Mode::Overview => self.enter(Mode::Overview),
            Key::Up | Key::Down if self.mode == Mode::Models => {
                self.index = step(self.index, key, self.changes().count());
            }
            Key::Up => self.scroll = self.scroll.saturating_sub(1),
            Key::Down => self.scroll = self.scroll.saturating_add(1),
            Key::Enter if self.mode == Mode::Preview => self.update()?,
            _ if self.mode != Mode::Overview => return Ok(key != Key::Char('q')),
            Key::Char('l') if !self.log.is_empty() => self.enter(Mode::Log),
            _ if self.job.is_some() => return Ok(false),
            Key::Char('i') if self.ai => self.start(true),
            Key::Char('m') if self.changes().next().is_some() => self.enter(Mode::Models),
            Key::Char('u') if self.commands().next().is_some() && self.process.is_none() => {
                self.enter(Mode::Preview);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
impl App {
    pub(super) fn doctor_open(&self) -> bool {
        self.tab == Tab::Doctor && self.query.is_none()
    }
    pub(in crate::tui) fn poll_doctor(&mut self) -> bool {
        if !self.doctor.live {
            return false;
        }
        let running = self.doctor.process.is_some();
        let changed = self.doctor.poll();
        if running && self.doctor.process.is_none() {
            self.notice = "Update batch finished. Reopen Doctor to check versions.".into();
        }
        if !self.doctor_open() {
            return false;
        }
        let log = batch::log();
        if self.doctor.log == log {
            return changed;
        }
        self.doctor.log = log;
        true
    }
    pub(super) fn doctor_key(&mut self, key: Key) -> Result<bool> {
        if key != Key::Enter || self.doctor.mode != Mode::Models {
            return self.doctor.action(key);
        }
        let choice = self.doctor.changes().nth(self.doctor.index).cloned();
        self.doctor.enter(Mode::Overview);
        let Some(c) = choice else { return Ok(true) };
        let Some(row) = self.rows.iter().find(|r| r.setting.key == c.key).copied() else {
            return Ok(true);
        };
        self.store.reload(&mut self.draft)?;
        if self.draft.value(row.setting) != c.current {
            self.notice = "Model changed since diagnosis. Reopen Doctor.".into();
            return Ok(true);
        }
        self.stage(row, &c.model)?;
        self.notice = format!("{} is ready to apply.", c.key);
        Ok(true)
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.probes.close();
    }
}
