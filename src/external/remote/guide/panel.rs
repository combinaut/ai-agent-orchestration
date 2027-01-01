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
mod phones;

const TICK: Duration = Duration::from_secs(1);

pub(crate) fn panel(state: PathBuf) -> io::Result<()> {
    let folder = Folder::open(state)?;
    let _lock = super::control::claim(&folder)?;
    let _session = Session::register("remote")?;
    let mut ui = Ui::enter()?;
    let mut panel = Panel {
        folder,
        window: None,
        current: None,
        selected: 0,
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
    selected: usize,
    notice: String,
}

impl Panel {
    fn drive(&mut self, ui: &mut Ui) -> io::Result<()> {
        loop {
            let page = self.poll()?;
            let next = Instant::now() + TICK;
            self.input(ui, &page, next)?;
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
        self.window = None;
    }

    fn online(&mut self, view: &View) -> io::Result<Page> {
        if self.current.is_some() && background::problem(&self.folder)?.is_some() {
            self.disconnect();
            return phones::live(&self.folder, view);
        }
        if view.progress.signed() {
            self.current = None;
        }
        if let (Some(pair), Some(window)) = (&mut self.current, &self.window) {
            let mut seconds = view.remaining;
            if view.expired {
                (*pair, seconds) = running::make(window, pair.name.clone())?;
            }
            return Ok(Page::adding(
                &view.origin,
                &pair.code,
                seconds,
                view.progress.passkey(),
            ));
        }
        let mut page = phones::live(&self.folder, view)?;
        if !self.notice.is_empty() {
            page.note.push('\n');
            page.note.push_str(&self.notice);
        }
        Ok(page)
    }
}
