use nix::unistd::{User, geteuid};
use std::{
    cell::OnceCell,
    io,
    path::{Path, PathBuf},
};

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
        fixture.get().map_or_else(
            || std::env::current_exe()?.canonicalize(),
            |f| Ok(f.executable.clone()),
        )
    })
}

pub(crate) fn inject(fixture: Fixture) {
    assert!(FIXTURE.with(|slot| slot.set(fixture).is_ok()));
}
