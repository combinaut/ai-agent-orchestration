use super::settings::App;
use crossterm::{
    cursor::Show,
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{DefaultTerminal, Terminal, backend::CrosstermBackend};
use rustix::termios::{QueueSelector, tcflush};
use signal_hook::{
    consts::signal::{SIGHUP, SIGINT, SIGTERM},
    flag,
};
use std::{
    io::{self, IsTerminal},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub(super) fn connected() -> bool {
    use rustix::event::{PollFd, PollFlags, poll};
    let stdin = io::stdin();
    let mut fds = [PollFd::new(&stdin, PollFlags::IN)];
    let closed = PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL;
    poll(&mut fds, Some(&rustix::time::Timespec::default())).map_or_else(
        |e| e == rustix::io::Errno::INTR,
        |_| !fds[0].revents().intersects(closed),
    ) && rustix::termios::tcgetattr(stdin).is_ok()
}

mod input;
pub(super) use input::Input;
pub(super) struct Screen(pub(super) Input);

impl Screen {
    pub(super) fn enter() -> io::Result<(Self, DefaultTerminal)> {
        terminal::enable_raw_mode()?;
        let mut guard = Self(Input::default());
        tcflush(io::stdin(), QueueSelector::IFlush)?;
        super::theme::initialize(&mut guard.0);
        execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
        let terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        Ok((guard, terminal))
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.0.stop_watching();
        let _ = execute!(
            io::stdout(),
            terminal::EndSynchronizedUpdate,
            DisableMouseCapture,
            Show,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

pub(super) fn run(app: &mut App) -> io::Result<u8> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other("settings popup requires a terminal"));
    }
    let stop = signals()?;
    let _session = crate::external::popup::Session::register("settings")?;
    drive_popup(app, &stop)
}

pub(super) fn draw(
    terminal: &mut DefaultTerminal,
    render: impl FnOnce(&mut ratatui::Frame),
) -> io::Result<()> {
    terminal.draw(|frame| {
        render(frame);
        super::theme::paint_popup(frame);
    })?;
    Ok(())
}

pub(super) fn signals() -> io::Result<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    for sig in [SIGTERM, SIGHUP, SIGINT] {
        flag::register(sig, Arc::clone(&stop))?;
    }
    Ok(stop)
}
fn drive_popup(app: &mut App, stop: &AtomicBool) -> io::Result<u8> {
    while !stop.load(Ordering::Relaxed) {
        let (mut guard, mut terminal) = Screen::enter()?;
        if drive(app, &mut terminal, stop, &mut guard.0).is_err() {
            return Ok(143);
        }
        drop(guard);
        if app.finished() {
            return Ok(0);
        }
        if app.open_editor && !stop.load(Ordering::Relaxed) {
            app.editor();
        }
    }
    Ok(143)
}

fn drive(
    app: &mut App,
    terminal: &mut DefaultTerminal,
    stop: &AtomicBool,
    input: &mut Input,
) -> io::Result<()> {
    let parent = rustix::process::getppid();
    let mut last = Instant::now();
    execute!(io::stdout(), terminal::BeginSynchronizedUpdate)?;
    draw(terminal, |f| app.draw(f))?;
    execute!(io::stdout(), terminal::EndSynchronizedUpdate)?;
    app.ready();
    while !stop.load(Ordering::Relaxed) && !app.finished() && !app.open_editor {
        if parent != rustix::process::getppid() || !connected() {
            return Err(io::Error::other("terminal closed"));
        }
        let refresh = last.elapsed() >= Duration::from_secs(3);
        if refresh {
            app.refresh();
            last = Instant::now();
        }
        let event = input.next()?;
        let theme = input.take_theme_changed();
        if let Some(event) = event {
            app.event(&event);
        } else if !theme && !refresh && !app.poll_doctor() && !app.poll_update() {
            continue;
        }
        if !app.finished() {
            draw(terminal, |f| app.draw(f))?;
        }
    }
    Ok(())
}

mod panel;
pub(super) use panel::{Panel, key, show};

mod frame;
pub(super) use frame::{button, buttons, divider, tab, text_area};
