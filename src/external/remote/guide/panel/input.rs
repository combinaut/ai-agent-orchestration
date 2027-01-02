use super::{
    DeviceFile, Instance, Instant, Key, Page, Panel, Request, Site, TICK, Ui, approve, background,
    io, running, setup,
};
use crate::external::remote::commands::{LockOut, SwitchOff};
use crate::{domain::remote::DeviceName, tui::remote::panel::Mode};

pub(super) enum Action {
    Start(bool),
    Stop(SwitchOff),
    Remove(LockOut),
    Add(DeviceName),
    Back(bool),
}

impl Panel {
    pub(super) fn drive(mut self, ui: &mut Ui) -> io::Result<()> {
        ui.message("Remote", "Checking…", "")?;
        let mut selected = 0;
        let mut pending = None;
        loop {
            let next = Instant::now() + TICK;
            let (panel, page) = super::work(ui, &mut pending, move || {
                let result = self.poll();
                (self, result)
            })?;
            self = panel;
            let page = match page {
                Ok(page) => page,
                Err(error) => {
                    ui.message("Cannot read Remote", &error.to_string(), "q close")?;
                    super::work::until(ui, &mut pending, next)?;
                    continue;
                }
            };
            let action = self.input(ui, &page, &mut selected, &mut pending, next);
            match action {
                Ok(None) => continue,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
                Err(e) => self.notice = e.to_string(),
                Ok(Some(action)) => {
                    self = self.run(ui, &mut pending, action)?;
                }
            }
            super::work::until(ui, &mut pending, next)?;
        }
    }

    fn run(self, ui: &mut Ui, pending: &mut Option<Key>, action: Action) -> io::Result<Self> {
        let message = match action {
            Action::Start(_) => "Starting Remote…",
            Action::Stop(_) => "Switching off…",
            Action::Remove(_) => "Locking out the device…",
            Action::Add(name) => return self.add(ui, pending, name),
            Action::Back(_) => {
                return super::work(ui, pending, move || self.execute(action));
            }
        };
        super::work::change(ui, pending, message, move || self.execute(action))
    }

    fn execute(mut self, action: Action) -> Self {
        self.notice = self
            .apply(action)
            .err()
            .map_or_else(String::new, |e| e.to_string());
        self
    }

    fn input(
        &mut self,
        ui: &mut Ui,
        page: &Page,
        selected: &mut usize,
        pending: &mut Option<Key>,
        next: Instant,
    ) -> io::Result<Option<Action>> {
        loop {
            *selected = (*selected).min(page.phones.len().saturating_sub(1));
            if page.mode == Mode::Ready
                && let Some(name) = self.resume.take()
            {
                return Ok(
                    running::name(ui, &self.folder, &page.login, Some(&name))?.map(Action::Add)
                );
            }
            ui.show(page, *selected)?;
            let key = if let Some(key) = pending.take() {
                key
            } else if Instant::now() >= next {
                return Ok(None);
            } else if let Some(key) = ui.read_key()? {
                key
            } else {
                continue;
            };
            match key {
                Key::Esc if self.current.is_some() => return Ok(Some(Action::Back(false))),
                Key::Esc | Key::Char('q') => return Err(io::ErrorKind::Interrupted.into()),
                Key::Up => {
                    *selected = selected.saturating_sub(1);
                    continue;
                }
                Key::Down => {
                    *selected += 1;
                    continue;
                }
                _ => {}
            }
            if let Some(action) = self.action(ui, page, *selected, key)? {
                return Ok(Some(action));
            }
        }
    }

    fn action(
        &mut self,
        ui: &mut Ui,
        page: &Page,
        selected: usize,
        key: Key,
    ) -> io::Result<Option<Action>> {
        match key {
            Key::Char('s') if matches!(page.mode, Mode::Ready | Mode::Unavailable) => {
                if !ui.ask(crate::tui::remote::STOP)? {
                    return Ok(None);
                }
                Ok(Some(Action::Stop(SwitchOff::begin(self.folder.clone())?)))
            }
            Key::Char('s') if page.mode == Mode::Off => {
                self.prepare(ui)?;
                Ok(Some(Action::Start(false)))
            }
            Key::Char('r') if page.mode == Mode::Unavailable => Ok(Some(Action::Start(true))),
            Key::Char('x') => {
                let Some(phone) = page.phones.get(selected) else {
                    return Ok(None);
                };
                if !ui.ask(&format!("Lock out {}?", phone.name.as_str()))? {
                    return Ok(None);
                }
                let change =
                    LockOut::begin(self.folder.clone(), &phone.name).map_err(io::Error::other)?;
                Ok(Some(Action::Remove(change)))
            }
            Key::Char('a') if page.mode == Mode::Ready => {
                Ok(running::name(ui, &self.folder, &page.login, None)?.map(Action::Add))
            }
            Key::Char('b') if self.current.is_some() => Ok(Some(Action::Back(true))),
            _ => Ok(None),
        }
    }

    fn prepare(&mut self, ui: &mut Ui) -> io::Result<()> {
        if self.folder.identity(background::APPROVED)?.is_some() {
            return Ok(());
        }
        ui.message("Remote", "Checking…", "")?;
        let file = DeviceFile::of_any_host(self.folder.clone());
        let guard = Instance::take(&self.folder)?
            .ok_or_else(|| io::Error::other("Close the guide first."))?;
        let id = setup::setup(ui, &file, &guard).map_err(io::Error::other)?;
        let route = approve(ui, &id)?;
        let site = Site::new(0, Some((id.host, id.login)))?;
        background::remember(&self.folder, &site, &route)
    }

    pub(super) fn apply(&mut self, action: Action) -> io::Result<()> {
        let path = self.folder.path("");
        match action {
            Action::Start(restart) => {
                self.disconnect();
                background::on(path, restart)?;
            }
            Action::Stop(change) => {
                self.disconnect();
                change.finish()?;
            }
            Action::Remove(change) => change.finish().map_err(io::Error::other)?,
            Action::Add(name) => {
                if let Some(window) = &mut self.window {
                    self.current = Some(running::start(window, &self.folder, name)?);
                }
            }
            Action::Back(back) => {
                self.ask(Request::Cancel)?;
                let pair = self.current.take();
                if back {
                    self.resume = pair.map(|pair| pair.name);
                }
            }
        }
        Ok(())
    }
}
