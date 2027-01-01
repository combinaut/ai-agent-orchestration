use super::{
    DeviceFile, Instance, Instant, Key, Page, Panel, Request, Site, TICK, Ui, approve, background,
    io, remote, running, setup,
};
use crate::{domain::remote::DeviceName, tui::remote::panel::Mode};

enum Action {
    Start(bool),
    Stop,
    Remove(DeviceName),
    Add(DeviceName),
    Back,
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
            let page = page?;
            let action = self.input(ui, &page, &mut selected, &mut pending, next);
            match action {
                Ok(None) => continue,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
                Err(e) => self.notice = e.to_string(),
                Ok(Some(action)) => {
                    self = super::work(ui, &mut pending, move || self.execute(action))?;
                }
            }
            super::work::until(ui, &mut pending, next)?;
        }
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
            ui.show(page, *selected)?;
            let key = if let Some(key) = pending.take() {
                key
            } else if Instant::now() >= next {
                return Ok(None);
            } else if let Some(key) = ui.key()? {
                key
            } else {
                continue;
            };
            match key {
                Key::Char('q') => return Err(io::ErrorKind::Interrupted.into()),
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
            Key::Char(' ') if matches!(page.mode, Mode::Ready | Mode::Unavailable) => Ok(ui
                .ask("Switch off? Phones must sign in again.")?
                .then_some(Action::Stop)),
            Key::Char(' ') if page.mode == Mode::Off => {
                self.prepare(ui)?;
                ui.message("Starting Remote…", "", "")?;
                Ok(Some(Action::Start(false)))
            }
            Key::Char('r') if page.mode == Mode::Unavailable => {
                ui.message("Starting Remote…", "", "")?;
                Ok(Some(Action::Start(true)))
            }
            Key::Char('x') => {
                let Some(phone) = page.phones.get(selected) else {
                    return Ok(None);
                };
                Ok(ui
                    .ask(&format!("Lock out {}?", phone.name.as_str()))?
                    .then(|| Action::Remove(phone.name.clone())))
            }
            Key::Char('a') if page.mode == Mode::Ready => {
                Ok(running::name(ui, "iPhone", true)?.map(Action::Add))
            }
            Key::Char('b') if self.current.is_some() => Ok(Some(Action::Back)),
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

    fn apply(&mut self, action: Action) -> io::Result<()> {
        let path = self.folder.path("");
        match action {
            Action::Start(restart) => {
                self.disconnect();
                background::on(path, restart)?;
            }
            Action::Stop => {
                self.disconnect();
                remote::off(path)?;
            }
            Action::Remove(name) => remote::lock_out(path, &name).map_err(io::Error::other)?,
            Action::Add(name) => {
                if let Some(window) = &self.window {
                    self.current = Some(running::make(window, name)?.0);
                }
            }
            Action::Back => {
                self.ask(Request::Cancel)?;
                self.current = None;
            }
        }
        Ok(())
    }
}
