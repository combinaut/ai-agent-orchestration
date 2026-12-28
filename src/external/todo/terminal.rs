use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    termios::{self, LocalModes, OptionalActions, SpecialCodeIndex, Termios},
};
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use std::io::{self, IsTerminal, Write};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) struct Terminal {
    saved: Option<Termios>,
    stop: Arc<AtomicBool>,
    signals: Vec<signal_hook::SigId>,
    tail: Vec<u8>,
}

impl Terminal {
    pub(super) fn enter() -> io::Result<Self> {
        let mut term = Self {
            saved: None,
            stop: Arc::default(),
            signals: Vec::new(),
            tail: Vec::new(),
        };
        for sig in [SIGHUP, SIGTERM, SIGINT] {
            term.signals
                .push(signal_hook::flag::register(sig, term.stop.clone())?);
        }
        if io::stdin().is_terminal() {
            let mut mode = termios::tcgetattr(io::stdin())?;
            term.saved = Some(mode.clone());
            mode.local_modes
                .remove(LocalModes::ECHO | LocalModes::ICANON);
            mode.special_codes[SpecialCodeIndex::VMIN] = 1;
            mode.special_codes[SpecialCodeIndex::VTIME] = 0;
            termios::tcsetattr(io::stdin(), OptionalActions::Drain, &mode)?;
            io::stdout().write_all(b"\x1b[?1000h\x1b[?1006h")?;
        }
        Ok(term)
    }
    pub(super) fn size(&self) -> (usize, usize) {
        self.saved
            .as_ref()
            .and_then(|_| termios::tcgetwinsize(io::stdin()).ok())
            .map_or((80, 24), |s| (s.ws_col.into(), s.ws_row.into()))
    }
    pub(super) fn next(&mut self, frame: &str) -> io::Result<Option<String>> {
        let mut out = io::stdout().lock();
        out.write_all(frame.as_bytes())?;
        out.flush()?;
        let stdin = io::stdin();
        let timeout = Timespec {
            tv_sec: 1,
            tv_nsec: 0,
        };
        let mut fds = [PollFd::new(&stdin, PollFlags::IN)];
        let ready = poll(&mut fds, Some(&timeout));
        if self.stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if ready? == 0 {
            return Ok(Some(String::new()));
        }
        let mut bytes = [0; 64];
        let n = rustix::io::read(&stdin, &mut bytes[..])?;
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(self.decode(&bytes[..n])))
    }
    fn decode(&mut self, bytes: &[u8]) -> String {
        self.tail.extend_from_slice(bytes);
        let mut text = String::new();
        let mut rest = 0;
        for chunk in self.tail.utf8_chunks() {
            text.push_str(chunk.valid());
            rest = if std::str::from_utf8(chunk.invalid()).is_err_and(|e| e.error_len().is_none()) {
                chunk.invalid().len()
            } else {
                0
            };
        }
        self.tail.drain(..self.tail.len() - rest);
        text
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if let Some(mode) = &self.saved {
            let _ = io::stdout().write_all(b"\x1b[?1000l\x1b[?1006l");
            let _ = io::stdout().flush();
            let _ = termios::tcsetattr(io::stdin(), OptionalActions::Drain, mode);
        }
        for sig in self.signals.drain(..) {
            signal_hook::low_level::unregister(sig);
        }
    }
}
