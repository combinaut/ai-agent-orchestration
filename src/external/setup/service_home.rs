use nix::unistd::{User, geteuid};
use std::{
    cell::OnceCell,
    io,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub(crate) struct Fixture {
    pub(crate) home: PathBuf,
    pub(crate) executable: PathBuf,
}

thread_local! {
    static FIXTURE: OnceCell<Fixture> = const { OnceCell::new() };
}

pub(super) fn allows(home: &Path) -> bool {
    let Ok(home) = home.canonicalize() else {
        return false;
    };
    FIXTURE.with(|fixture| {
        let account = fixture.get().map(|f| f.home.clone()).or_else(account_home);
        account.and_then(|dir| dir.canonicalize().ok()) == Some(home)
    })
}

fn account_home() -> Option<PathBuf> {
    User::from_uid(geteuid())
        .ok()
        .flatten()
        .map(|user| user.dir)
}

pub(super) fn executable() -> io::Result<PathBuf> {
    FIXTURE.with(|fixture| {
        fixture
            .get()
            .map_or_else(installed_executable, |f| Ok(f.executable.clone()))
    })
}

fn installed_executable() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?.canonicalize()?;
    if let Some(prefix) = crate::external::update::prefix(&exe) {
        let stable = prefix.join("bin/orch");
        if stable.canonicalize().is_ok_and(|target| target == exe) {
            return Ok(stable);
        }
        return Err(io::Error::other(format!(
            "Homebrew launcher {} does not point to this installation. Check brew link orch.",
            stable.display()
        )));
    }
    Ok(exe)
}

pub(crate) fn inject(fixture: Fixture) {
    assert!(FIXTURE.with(|slot| slot.set(fixture).is_ok()));
}

#[cfg(feature = "remote")]
pub(crate) fn inherit() -> impl FnOnce() {
    let fixture = FIXTURE.with(|slot| slot.get().cloned());
    move || {
        if let Some(fixture) = fixture {
            inject(fixture);
        }
    }
}
