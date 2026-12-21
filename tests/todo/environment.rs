use std::{env, path::Path, process::Command};

pub(super) fn isolate(cmd: &mut Command, home: &Path) {
    let path = env::var_os("PATH").unwrap();
    let dirs = env::split_paths(&path).filter(|dir| !dir.ends_with("mise/shims"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", env::join_paths(dirs).unwrap())
        .env("PYTHONDONTWRITEBYTECODE", "1");
}
