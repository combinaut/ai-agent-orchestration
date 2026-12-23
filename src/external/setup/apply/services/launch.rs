use super::{Error, Mode, Path, run};
use std::time::Duration;

fn pause() {
    std::thread::sleep(Duration::from_millis(500));
}

pub(super) fn start(domain: &str, label: &str, file: &Path) -> Result<(), Error> {
    register(
        domain,
        label,
        &file.to_string_lossy(),
        |args| run(Path::new("launchctl"), args).map(drop),
        pause,
    )
}

fn register(
    domain: &str,
    label: &str,
    file: &str,
    mut ctl: impl FnMut(&[&str]) -> Result<(), Error>,
    pause: impl Fn(),
) -> Result<(), Error> {
    bootstrap(domain, label, file, &mut ctl, &pause)?;
    if let Err(e) = ctl(&["kickstart", label]) {
        let _ = ctl(&["bootout", label]);
        wait(label, || Ok(ctl(&["print", label]).is_ok()), pause)?;
        return Err(Error::Probe(format!(
            "kickstart failed, unloaded {label}: {e}"
        )));
    }
    Ok(())
}

pub(super) fn wait_unloaded(label: &str) -> Result<(), Error> {
    wait(
        label,
        || {
            Ok(
                super::super::child::run("launchctl", |c| c.args(["print", label]))?
                    .status
                    .success(),
            )
        },
        pause,
    )
}

fn wait(
    label: &str,
    mut loaded: impl FnMut() -> Result<bool, Error>,
    pause: impl Fn(),
) -> Result<(), Error> {
    for _ in 0..40 {
        if !loaded()? {
            return Ok(());
        }
        pause();
    }
    Err(Error::Probe(format!(
        "still loaded. Run launchctl bootout {label} then run orch setup again"
    )))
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

pub(super) fn control(dir: &Path, name: &str, mode: Mode) -> Result<(), Error> {
    let domain = format!("gui/{}", rustix::process::geteuid().as_raw());
    let label = format!("{domain}/{}", name.trim_end_matches(".plist"));
    let ctl = |args: &[&str]| run(Path::new("launchctl"), args);
    if mode == Mode::Restart {
        return ctl(&["kickstart", "-k", &label]).map(drop);
    }
    if ctl(&["print", &label]).is_ok() {
        ctl(&["bootout", &label]).map_err(|e| {
            Error::Probe(format!(
                "{e}. Run launchctl bootout {label} then run orch setup again"
            ))
        })?;
        wait_unloaded(&label)?;
    }
    if mode == Mode::Register {
        let file = dir.join(name);
        start(&domain, &label, &file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waits_for_unload_and_accepts_loaded_jobs() {
        check_attempts(true);
        check_attempts(false);
    }

    fn check_attempts(loaded: bool) {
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

#[cfg(test)]
mod lifecycle {
    use super::*;
    #[test]
    fn bootstrapped_job_gets_kickstart() {
        let mut calls = vec![];
        register(
            "gui/7",
            "gui/7/job",
            "a b",
            |args| {
                calls.push(args.join(" "));
                Ok(())
            },
            || panic!(),
        )
        .unwrap();
        assert_eq!(calls, ["bootstrap gui/7 a b", "kickstart gui/7/job"]);
    }

    fn failure(linger: usize) -> (String, usize) {
        let mut probes = 0;
        let mut stopped = false;
        let err = register(
            "gui/7",
            "gui/7/job",
            "path",
            |args| {
                match args[0] {
                    "kickstart" => return Err(Error::Probe("unavailable".into())),
                    "bootout" => stopped = true,
                    "print" => {
                        assert!(stopped);
                        probes += 1;
                        return (probes <= linger)
                            .then_some(())
                            .ok_or_else(|| Error::Probe("absent".into()));
                    }
                    _ => (),
                }
                Ok(())
            },
            || {},
        )
        .unwrap_err();
        (err.to_string(), probes)
    }

    #[test]
    fn waits_for_late_unload_and_names_stuck_job() {
        let (err, count) = failure(3);
        assert_eq!(count, 4);
        assert!(err.contains("unloaded gui/7/job"));
        let (err, count) = failure(usize::MAX);
        assert_eq!(count, 40);
        assert!(err.contains("launchctl bootout gui/7/job then run orch setup again"));
    }
}
