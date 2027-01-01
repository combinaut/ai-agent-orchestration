use super::{
    DeviceFile, Instance, Instant, Key, Page, Panel, Request, Site, Ui, approve, background, io,
    remote, running, setup,
};
use crate::tui::remote::panel::Mode;
impl Panel {
    pub(super) fn input(&mut self, ui: &mut Ui, page: &Page, next: Instant) -> io::Result<()> {
        while Instant::now() < next {
            self.selected = self.selected.min(page.phones.len().saturating_sub(1));
            ui.show(page, self.selected)?;
            let Some(key) = ui.key()? else { continue };
            if key == Key::Char('q') {
                return Err(io::ErrorKind::Interrupted.into());
            }
            self.notice.clear();
            match key {
                Key::Up => {
                    self.selected = self.selected.saturating_sub(1);
                    continue;
                }
                Key::Down => {
                    self.selected += 1;
                    continue;
                }
                _ => {}
            }
            match self.action(ui, page, key) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
                Err(e) => self.notice = e.to_string(),
                Ok(()) => {}
            }
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            break;
        }
        Ok(())
    }

    fn action(&mut self, ui: &mut Ui, page: &Page, key: Key) -> io::Result<()> {
        match key {
            Key::Char(' ') if matches!(page.mode, Mode::Ready | Mode::Unavailable) => {
                if ui.ask("Switch off? Phones must sign in again.")? {
                    self.disconnect();
                    remote::off(self.folder.path(""))?;
                }
            }
            Key::Char(' ') if page.mode == Mode::Off => self.start(ui, false)?,
            Key::Char('r') if page.mode == Mode::Unavailable => self.start(ui, true)?,
            Key::Char('x') => self.remove(ui, page)?,
            Key::Char('a') if page.mode == Mode::Ready => {
                if let Some(window) = &self.window {
                    self.current = running::issue(ui, window, true)?;
                }
            }
            Key::Char('b') if self.current.is_some() => {
                self.ask(Request::Cancel)?;
                self.current = None;
            }
            _ => return Ok(()),
        }
        Ok(())
    }

    fn start(&mut self, ui: &mut Ui, restart: bool) -> io::Result<()> {
        self.disconnect();
        if !restart && self.folder.identity(background::APPROVED)?.is_none() {
            let file = DeviceFile::of_any_host(self.folder.clone());
            let guard = Instance::take(&self.folder)?
                .ok_or_else(|| io::Error::other("Close the guide first."))?;
            let id = setup::setup(ui, &file, &guard).map_err(io::Error::other)?;
            let route = approve(ui, &id)?;
            let site = Site::new(0, Some((id.host, id.login)))?;
            background::remember(&self.folder, &site, &route)?;
        }
        ui.message("Starting Remote…", "", "")?;
        background::on(self.folder.path(""), restart)
    }

    fn remove(&self, ui: &mut Ui, page: &Page) -> io::Result<()> {
        let Some(phone) = page.phones.get(self.selected) else {
            return Ok(());
        };
        if ui.ask(&format!("Lock out {}?", phone.name.as_str()))? {
            remote::lock_out(self.folder.path(""), &phone.name).map_err(io::Error::other)?;
        }
        Ok(())
    }
}
