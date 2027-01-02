use super::{
    DeviceFile, Folder, Instance, Site, Status, Ui, approve,
    control::{Request, View, Window},
    running::{self, Pair},
    setup, status,
};
use crate::{
    external::{
        popup::Session,
        remote::{self, background, instance},
    },
    tui::remote::panel::Page,
};
use crossterm::event::KeyCode as Key;
use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant},
};
mod input;
use input::Action;
mod phones;

const TICK: Duration = Duration::from_secs(1);

pub(crate) fn panel(state: PathBuf) -> io::Result<()> {
    let folder = Folder::open(state)?;
    let _session = Session::register("remote")?;
    let mut ui = Ui::enter()?;
    ui.popup = true;
    let _lock = match super::control::claim(&folder) {
        Ok(lock) => lock,
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => return busy(&mut ui),
        Err(e) => return Err(e),
    };
    let panel = Panel {
        folder,
        window: None,
        current: None,
        resume: None,
        notice: String::new(),
    };
    match panel.drive(&mut ui) {
        Err(e) if e.kind() == io::ErrorKind::Interrupted => Ok(()),
        result => result,
    }
}

struct Panel {
    folder: Folder,
    window: Option<Window<'static>>,
    current: Option<Pair>,
    resume: Option<crate::domain::remote::DeviceName>,
    notice: String,
}

impl Panel {
    fn device_name(
        &self,
        ui: &mut Ui,
        page: &Page,
        previous: Option<&crate::domain::remote::DeviceName>,
    ) -> io::Result<Option<Action>> {
        Ok(running::name(ui, &self.folder, &page.login, previous)?.map(Action::Add))
    }

    fn add(
        mut self,
        ui: &mut Ui,
        pending: &mut Option<Key>,
        name: &crate::domain::remote::DeviceName,
    ) -> io::Result<Self> {
        loop {
            let action = Action::Add(name.clone());
            let (panel, result) = work(ui, pending, true, move || {
                let result = self.apply(action);
                (self, result)
            })?;
            self = panel;
            match result {
                Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => (),
                result => {
                    self.notice = result.err().map_or_else(String::new, |e| e.to_string());
                    return Ok(self);
                }
            }
            if !running::retry_pairing(ui)? {
                return Ok(self);
            }
        }
    }

    fn poll(&mut self) -> io::Result<Page> {
        let active = background::enabled(&self.folder)?;
        let running = instance::running(&self.folder)?;
        if active
            && running
            && let Ok(view) = self.service()
        {
            return self.online(&view);
        }
        self.disconnect();
        let mut page = phones::saved(&self.folder, active, running)?;
        if !self.notice.is_empty() {
            page.note.push('\n');
            page.note.push_str(&self.notice);
        }
        Ok(page)
    }

    fn service(&mut self) -> io::Result<View> {
        if self.window.is_none() {
            self.window = Some(Window::attach(&self.folder)?);
        }
        self.ask(Request::View)
    }

    fn ask(&self, request: Request) -> io::Result<View> {
        self.window
            .as_ref()
            .ok_or_else(|| io::Error::other("Remote is off."))?
            .ask(request)
    }

    fn disconnect(&mut self) {
        self.current = None;
        self.resume = None;
        self.window = None;
    }

    fn online(&mut self, view: &View) -> io::Result<Page> {
        if self.current.is_some() && background::problem(&self.folder)?.is_some() {
            self.disconnect();
            return phones::live(&self.folder, view);
        }
        if view.progress.signed() && self.current.take().is_some() {
            self.notice = crate::tui::remote::HOME_SCREEN.into();
        }
        let (Some(pair), Some(window)) = (&mut self.current, &self.window) else {
            return self.list(view);
        };
        let mut seconds = view.remaining;
        if view.expired {
            match running::make(window, pair.name.clone()) {
                Ok(next) => (*pair, seconds) = next,
                Err(error) => {
                    self.current = None;
                    self.notice = format!("Could not renew the code. {error}");
                    return self.list(view);
                }
            }
        }
        Ok(Page::adding(
            &view.origin,
            &pair.code,
            seconds,
            view.progress.passkey(),
        ))
    }

    fn list(&self, view: &View) -> io::Result<Page> {
        let mut page = phones::live(&self.folder, view)?;
        if !self.notice.is_empty() {
            page.note.push('\n');
            page.note.push_str(&self.notice);
        }
        Ok(page)
    }
}

#[cfg(test)]
mod tests;

fn busy(ui: &mut Ui) -> io::Result<()> {
    loop {
        ui.message(
            "Remote",
            "Close the other Remote window first.",
            "any key close",
        )?;
        match ui.key() {
            Ok(None) => (),
            Ok(Some(_)) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Ok(()),
            Err(e) => return Err(e),
        }
    }
}

mod work;
pub(super) use work::check;
use work::work;
