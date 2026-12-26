use super::{Probes, io};
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::Signals,
};
use std::sync::OnceLock;

pub(super) static DOWNLOADS: OnceLock<Probes> = OnceLock::new();

pub(crate) fn watch_downloads(interactive: bool) -> io::Result<()> {
    let mut signals = Signals::new([SIGHUP, SIGINT, SIGTERM])?;
    let probes = DOWNLOADS.get_or_init(Probes::default).clone();
    std::thread::Builder::new()
        .name("setup-signals".into())
        .spawn(move || {
            let Some(signal) = signals.forever().next() else {
                return;
            };
            probes.close();
            if !interactive {
                std::process::exit(128 + signal);
            }
        })?;
    Ok(())
}
