use rustix::{
    event::{PollFd, PollFlags, poll},
    io::{FdFlags, fcntl_setfd},
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
    termios::{LocalModes, Winsize, tcgetattr, tcsetwinsize},
};
use std::{
    ffi::OsStr,
    fs::{File, OpenOptions},
    io::Read,
    os::unix::ffi::OsStrExt,
    time::{Duration, Instant},
};
use subprocess::Job;

const LIMIT: Duration = Duration::from_secs(20);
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
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .open(OsStr::from_bytes(name.as_bytes()))
        .unwrap();
    tcsetwinsize(
        &slave,
        Winsize {
            ws_row: 28,
            ws_col: 110,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    (master.into(), slave)
}

#[track_caller]
pub(crate) fn picture(master: &mut File, marker: &[u8]) -> String {
    picture_all(master, &[marker])
}

#[track_caller]
pub(crate) fn picture_all(master: &mut File, markers: &[&[u8]]) -> String {
    let start = Instant::now();
    let mut screen = Vec::new();
    while !markers
        .iter()
        .all(|marker| screen.windows(marker.len()).any(|w| w == *marker))
    {
        let timeout = LIMIT
            .checked_sub(start.elapsed())
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(
            poll(&mut [PollFd::new(&*master, PollFlags::IN)], Some(&timeout)).unwrap(),
            1,
            "waiting for {:?} in {:?}",
            markers
                .iter()
                .map(|marker| String::from_utf8_lossy(marker))
                .collect::<Vec<_>>(),
            String::from_utf8_lossy(&screen[screen.len().saturating_sub(900)..])
        );
        let mut buf = [0; 8192];
        let n = master.read(&mut buf).unwrap();
        assert!(n > 0 && screen.len() < 1 << 20);
        screen.extend_from_slice(&buf[..n]);
    }
    String::from_utf8_lossy(&screen).into_owned()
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
