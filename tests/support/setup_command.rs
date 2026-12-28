use super::{Command, Path, setup_fixture};
use std::{env, ffi::OsString, io::IsTerminal, process::ExitCode};

pub(super) fn command(root: &Path, adapter: &str) -> Command {
    let mut command = fixture(root);
    configure(&mut command, root, adapter).arg("setup");
    command
}

pub(super) fn configure<'a>(
    command: &'a mut Command,
    root: &Path,
    adapter: &str,
) -> &'a mut Command {
    command
        .env_clear()
        .env("HOME", root)
        .env("CI", "true")
        .env("ORCH_INSTALL_PROGRESS", "1")
        .env("ORCH_ENV", adapter)
        .env(
            "PATH",
            format!(
                "{0}/bin:{0}/bin/plain:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
                root.display()
            ),
        )
        .env("ORCH_REPO_URL", setup_fixture::origin(root))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
}

pub(super) const FIXTURE_ARGS: &[&str] = &[
    "--exact",
    "--ignored",
    "--nocapture",
    "--",
    "setup_command::service_fixture",
];

pub(super) fn cli_stdout(stdout: &str) -> &str {
    stdout.strip_prefix("\nrunning 1 test\n").unwrap_or(stdout)
}

pub(super) fn fixture(root: &Path) -> Command {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(FIXTURE_ARGS).arg(root);
    command
}

#[test]
#[ignore = "Run by isolated setup subprocesses"]
fn service_fixture() {
    if std::io::stdin().is_terminal() {
        rustix::process::setsid().expect("isolate the fixture terminal");
    }
    let mut args = env::args_os().skip(FIXTURE_ARGS.len() + 1);
    let home = args.next().unwrap().into();
    let binary = OsString::from(env!("CARGO_BIN_EXE_orch"));
    let cli = std::iter::once(binary.clone()).chain(args);
    let code = orch::run_setup_fixture(home, binary.into(), cli);
    let status = (0..=u8::MAX).find(|n| code == ExitCode::from(*n)).unwrap();
    std::process::exit(i32::from(status));
}
