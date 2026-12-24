use crossterm::{
    event::{self, Event},
    terminal,
};
use rustix::{
    event::{PollFd, PollFlags, poll},
    io::read,
};
use std::{
    io::{self, Write},
    time::{Duration, Instant},
};

const LIMIT: usize = 4096;
const LIGHT: &[u8] = b"\x1b[?997;2n";
const DARK: &[u8] = b"\x1b[?997;1n";

#[derive(Default)]
pub(in crate::tui) struct Input {
    bytes: Vec<u8>,
    pending: bool,
    size: Option<(u16, u16)>,
}

impl Input {
    pub(in crate::tui) fn scheme(&mut self) -> Option<&'static str> {
        self.size = terminal::size().ok();
        let mut output = io::stdout().lock();
        output.write_all(b"\x1b[?996n").ok()?;
        output.flush().ok()?;
        self.pending = true;
        let deadline = Instant::now() + Duration::from_millis(100);
        while self.bytes.len() < LIMIT && self.receive(deadline).ok()? {
            if let Some(mode) = self.reply() {
                return Some(mode);
            }
        }
        None
    }

    fn reply(&mut self) -> Option<&'static str> {
        let pos = self
            .bytes
            .windows(LIGHT.len())
            .position(|s| s == LIGHT || s == DARK)?;
        let mode = if self.bytes[pos..].starts_with(LIGHT) {
            "light"
        } else {
            "dark"
        };
        self.bytes.drain(pos..pos + LIGHT.len());
        self.pending = false;
        Some(mode)
    }

    fn receive(&mut self, deadline: Instant) -> io::Result<bool> {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return Ok(false);
        };
        let stdin = io::stdin();
        let mut fds = [PollFd::new(&stdin, PollFlags::IN)];
        if poll(&mut fds, Some(&left.try_into().map_err(io::Error::other)?))? == 0 {
            return Ok(false);
        }
        if self.bytes.len() == LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "terminal event exceeds input limit",
            ));
        }
        let mut buf = [0; LIMIT];
        let n = read(stdin, &mut buf[..LIMIT - self.bytes.len()])?;
        self.bytes.extend_from_slice(&buf[..n]);
        Ok(n > 0)
    }

    pub(in crate::tui) fn next(&mut self) -> io::Result<Option<Event>> {
        let wait = Duration::from_millis(100);
        if !self.pending && self.bytes.is_empty() {
            return event::poll(wait)?.then(event::read).transpose();
        }
        if let Ok((w, h)) = terminal::size()
            && self.size.replace((w, h)) != Some((w, h))
        {
            return Ok(Some(Event::Resize(w, h)));
        }
        let deadline = Instant::now() + wait;
        loop {
            self.reply();
            if let Some(event) = self.buffered(false) {
                return Ok(Some(event));
            }
            if !self.receive(deadline)? {
                return Ok(self.buffered(true));
            }
        }
    }

    fn buffered(&mut self, timeout: bool) -> Option<Event> {
        if self.bytes.len() > 1 && (LIGHT.starts_with(&self.bytes) || DARK.starts_with(&self.bytes))
        {
            return None;
        }
        let start = if self.bytes.first() == Some(&27) && (self.bytes.len() > 1 || !timeout) {
            2
        } else {
            1
        };
        for n in start..=self.bytes.len() {
            match terminput::Event::parse_from(&self.bytes[..n]) {
                Ok(None) => (),
                Ok(Some(e)) => {
                    self.bytes.drain(..n);
                    return terminput_crossterm::to_crossterm(e).ok();
                }
                Err(_) => {
                    self.bytes.drain(..n);
                    return None;
                }
            }
        }
        None
    }
}
