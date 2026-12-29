use super::{Screen, signals};
use crate::external::popup::Session;
use crossterm::{
    event::{
        DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode as Key, KeyEventKind,
        KeyModifiers,
    },
    execute,
    terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate},
};
use ratatui::{DefaultTerminal, Frame};
use std::{
    io::{self, IsTerminal},
    process::ExitCode,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

const TERMINATED: u8 = 128 + 15;
pub(in crate::tui) trait Panel {
    fn draw(&mut self, frame: &mut Frame);
    fn ready(&mut self) -> io::Result<bool> {
        Ok(true)
    }
    fn tick(&mut self) -> bool;
    fn event(&mut self, event: &Event) -> bool;
}

pub(in crate::tui) fn key(event: &Event) -> Option<Key> {
    let Event::Key(k) = event else { return None };
    if k.kind == KeyEventKind::Release {
        return None;
    }
    if k.modifiers.contains(KeyModifiers::CONTROL) {
        return (k.code == Key::Char('c')).then_some(Key::Char('\x03'));
    }
    (!k.modifiers.contains(KeyModifiers::ALT)).then_some(k.code)
}

struct Paste;
impl Drop for Paste {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableBracketedPaste);
    }
}

pub(in crate::tui) fn show(name: Option<&str>, app: &mut impl Panel) -> io::Result<ExitCode> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other("popup requires a terminal"));
    }
    let stop = signals()?;
    let (mut guard, mut terminal) = Screen::enter()?;
    let _paste = Paste;
    execute!(io::stdout(), EnableBracketedPaste, BeginSynchronizedUpdate)?;
    super::draw(&mut terminal, |f| app.draw(f))?;
    let session = name.map(Session::register).transpose()?.flatten();
    if !app.ready()? {
        return Ok(ExitCode::SUCCESS);
    }
    execute!(io::stdout(), EndSynchronizedUpdate)?;
    let closed = drive(app, &mut terminal, &mut guard.0, || {
        stop.load(Ordering::Relaxed) || session.as_ref().is_some_and(Session::replaced)
    });
    Ok(if closed.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(TERMINATED)
    })
}

fn drive(
    app: &mut impl Panel,
    terminal: &mut DefaultTerminal,
    input: &mut super::Input,
    stop: impl Fn() -> bool,
) -> io::Result<()> {
    let parent = rustix::process::getppid();
    let mut pane = crate::external::popup::Pane::default();
    let mut last = Instant::now();
    loop {
        if stop()
            || pane.gone()
            || parent != rustix::process::getppid()
            || rustix::termios::tcgetattr(io::stdin()).is_err()
        {
            return Err(io::Error::other("terminal closed"));
        }
        let event = input.next()?;
        let theme = input.take_theme_changed();
        if event.as_ref().is_some_and(|e| app.event(e)) {
            return Ok(());
        }
        let tick = last.elapsed() >= Duration::from_millis(200);
        if event.is_none() && !theme && !tick {
            continue;
        }
        if tick && app.tick() {
            return Ok(());
        }
        if tick {
            last = Instant::now();
        }
        super::draw(terminal, |f| app.draw(f))?;
    }
}
