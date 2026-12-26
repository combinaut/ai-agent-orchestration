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
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";
const LIGHT: &[u8] = b"\x1b[?997;2n";
const DARK: &[u8] = b"\x1b[?997;1n";

#[derive(Default)]
pub(in crate::tui) struct Input {
    bytes: Vec<u8>,
    pending: bool,
    pasting: bool,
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
        if self.pasting {
            return None;
        }
        let boundary = self
            .bytes
            .windows(PASTE_START.len())
            .position(|s| s == PASTE_START)
            .unwrap_or(self.bytes.len());
        let pos = self.bytes[..boundary]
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
        self.next_for(Duration::from_millis(100))
    }

    pub(in crate::tui) fn next_for(&mut self, wait: Duration) -> io::Result<Option<Event>> {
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
        if self.bytes.starts_with(PASTE_START) && !self.pasting {
            self.bytes.drain(..PASTE_START.len());
            self.pasting = true;
        }
        if self.pasting {
            return self.paste();
        }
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

    fn paste(&mut self) -> Option<Event> {
        let end = self
            .bytes
            .windows(PASTE_END.len())
            .position(|s| s == PASTE_END);
        let (length, consumed) = if let Some(end) = end {
            self.pasting = false;
            (end, end + PASTE_END.len())
        } else {
            if self.bytes.len() < LIMIT {
                return None;
            }
            let mut cut = LIMIT - PASTE_END.len() + 1;
            while cut > LIMIT - PASTE_END.len() - 2 && self.bytes[cut] & 0xc0 == 0x80 {
                cut -= 1;
            }
            (cut, cut)
        };
        let text = String::from_utf8_lossy(&self.bytes[..length]).into_owned();
        self.bytes.drain(..consumed);
        Some(Event::Paste(text))
    }
}

#[test]
fn paste_chunks_preserve_utf8_and_embedded_colour_bytes() {
    let text = format!(
        "{}界{}{}",
        "x".repeat(LIMIT - 6),
        "\x1b[?997;2n",
        "y".repeat(LIMIT)
    );
    let stream = format!("\x1b[200~{text}\x1b[201~");
    let mut input = Input {
        pending: true,
        ..Input::default()
    };
    let mut result = String::new();
    let mut rest = stream.as_bytes();
    while !rest.is_empty() {
        let count = rest.len().min(LIMIT - input.bytes.len());
        input.bytes.extend_from_slice(&rest[..count]);
        rest = &rest[count..];
        assert_eq!(input.reply(), None);
        if let Some(Event::Paste(part)) = input.buffered(false) {
            result.push_str(&part);
        } else {
            assert!(input.bytes.len() < LIMIT);
        }
    }
    assert_eq!(result, text);
    assert_eq!(input.bytes, Vec::<u8>::new());
    assert!(!input.pasting);
}
