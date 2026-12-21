use super::{Error, Path, run, wait_unloaded};
use std::time::Duration;

pub(super) fn start(domain: &str, label: &str, file: &Path) -> Result<(), Error> {
    bootstrap(
        domain,
        label,
        &file.to_string_lossy(),
        |args| run(Path::new("launchctl"), args).map(drop),
        || std::thread::sleep(Duration::from_millis(500)),
    )?;
    if let Err(e) = run(Path::new("launchctl"), &["kickstart", label]) {
        let _ = run(Path::new("launchctl"), &["bootout", label]);
        wait_unloaded(label)?;
        return Err(Error::Probe(format!(
            "kickstart failed, unloaded {label}: {e}"
        )));
    }
    Ok(())
}

fn bootstrap(
    domain: &str,
    label: &str,
    file: &str,
    mut ctl: impl FnMut(&[&str]) -> Result<(), Error>,
    pause: impl Fn(),
) -> Result<(), Error> {
    for attempt in 1..=5 {
        let Err(e) = ctl(&["bootstrap", domain, file]) else {
            return Ok(());
        };
        if ctl(&["print", label]).is_ok() {
            return Ok(());
        }
        if attempt == 5 {
            return Err(e);
        }
        pause();
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waits_for_unload_and_accepts_loaded_jobs() {
        for loaded in [false, true] {
            let mut tries = 0;
            let result = bootstrap(
                "gui",
                "label",
                "file",
                |args| {
                    if args[0] == "bootstrap" {
                        tries += 1;
                    }
                    if loaded && args[0] == "print" {
                        return Ok(());
                    }
                    Err(Error::Probe("I/O".into()))
                },
                || {},
            );
            assert_eq!(result.is_ok(), loaded);
            assert_eq!(tries, if loaded { 1 } else { 5 });
        }
    }
}
