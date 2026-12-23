use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::{Mode, OFlags, open},
    io::{FdFlags, fcntl_setfd},
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
    termios::{LocalModes, Winsize, tcgetattr, tcsetwinsize},
};
use std::{
    ffi::OsStr,
    fs::File,
    io::Read,
    num::NonZeroU16,
    os::unix::ffi::OsStrExt,
    time::{Duration, Instant},
};
use subprocess::Job;

const LIMIT: Duration = Duration::from_secs(20);
const ROWS: NonZeroU16 = NonZeroU16::new(28).unwrap();
const COLS: NonZeroU16 = NonZeroU16::new(110).unwrap();
pub(crate) struct Popup(pub Job);

impl Drop for Popup {
    fn drop(&mut self) {
        if self.0.poll().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

pub(crate) fn terminal() -> (File, File) {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    fcntl_setfd(&master, FdFlags::CLOEXEC).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let name = ptsname(&master, Vec::new()).unwrap();
    let slave = open(
        OsStr::from_bytes(name.as_bytes()),
        OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .unwrap();
    tcsetwinsize(
        &slave,
        Winsize {
            ws_row: ROWS.get(),
            ws_col: COLS.get(),
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    (master.into(), slave.into())
}

#[track_caller]
pub(crate) fn picture(master: &mut File, marker: &[u8]) -> String {
    picture_all(master, &[marker])
}

#[track_caller]
pub(crate) fn picture_all(master: &mut File, markers: &[&[u8]]) -> String {
    String::from_utf8_lossy(&read_output(master, markers)).into_owned()
}

#[track_caller]
fn read_output(master: &mut File, markers: &[&[u8]]) -> Vec<u8> {
    let deadline = Instant::now() + LIMIT;
    let mut screen = Vec::new();
    while !markers
        .iter()
        .all(|marker| screen.windows(marker.len()).any(|w| w == *marker))
    {
        let mut buf = [0; 8192];
        let n = read_chunk(master, deadline, &mut buf);
        assert!(
            n > 0 && screen.len() < 1 << 20,
            "waiting for {:?} in {:?}",
            markers
                .iter()
                .map(|marker| String::from_utf8_lossy(marker))
                .collect::<Vec<_>>(),
            String::from_utf8_lossy(&screen[screen.len().saturating_sub(900)..])
        );
        screen.extend_from_slice(&buf[..n]);
    }
    screen
}

fn read_chunk(master: &mut File, deadline: Instant, buf: &mut [u8]) -> usize {
    let remaining = deadline.saturating_duration_since(Instant::now());
    let timeout = remaining.try_into().unwrap();
    if remaining.is_zero()
        || poll(&mut [PollFd::new(&*master, PollFlags::IN)], Some(&timeout)).unwrap() == 0
    {
        return 0;
    }
    master.read(buf).unwrap()
}

#[allow(dead_code)]
pub(crate) struct Screen(vt100::Parser);

#[allow(dead_code)]
impl Screen {
    #[track_caller]
    pub(crate) fn ready(master: &mut File) -> Self {
        let mut parser = vt100::Parser::new(ROWS, COLS, 0);
        parser.process(&read_output(master, &[b"\x1b[?2026l"]));
        Self(parser)
    }

    #[track_caller]
    pub(crate) fn wait_for(&mut self, master: &mut File, marker: &str) -> String {
        let deadline = Instant::now() + LIMIT;
        let mut buf = [0; 8192];
        loop {
            let screen = self.0.screen().contents();
            if screen.contains(marker) {
                return screen;
            }
            let n = read_chunk(master, deadline, &mut buf);
            assert!(n > 0, "waiting for {marker:?} in {screen:?}");
            self.0.process(&buf[..n]);
        }
    }
}

pub(crate) fn restored(slave: &File, before: &rustix::termios::Termios) {
    let after = tcgetattr(slave).unwrap();
    assert_eq!(
        before.local_modes - LocalModes::PENDIN,
        after.local_modes - LocalModes::PENDIN
    );
    assert_eq!(before.input_modes, after.input_modes);
    assert_eq!(before.output_modes, after.output_modes);
    assert_eq!(before.control_modes, after.control_modes);
}
