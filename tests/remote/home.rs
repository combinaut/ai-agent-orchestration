use crate::terminal::{Popup, picture, terminal};
use rustix::process::{Pid, Signal, kill_process};
use std::{
    fs::{self, File},
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    time::Duration,
};
use subprocess::{Exec, Redirection};

const LIMIT: Duration = Duration::from_secs(10);
pub(crate) const DEVICES: &str = include_str!("../fixtures/remote/devices.json");

pub(crate) struct Home(tempfile::TempDir);

pub(crate) struct Outcome {
    pub(crate) code: Option<u32>,
    pub(crate) text: String,
}

pub(crate) struct Server {
    pub(crate) process: Popup,
    /// The first lines on the screen.
    pub(crate) shown: String,
    _screen: File,
}

impl Home {
    pub(crate) fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        let mut folder = fs::DirBuilder::new();
        folder.recursive(true).mode(0o700);
        folder.create(home.state("")).unwrap();
        home
    }

    pub(crate) fn with_a_phone() -> Self {
        let home = Self::new();
        let file = home.state("devices.json");
        fs::write(&file, DEVICES).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
        home
    }

    pub(crate) fn state(&self, name: &str) -> PathBuf {
        self.0.path().join(".orch/state/remote").join(name)
    }

    pub(crate) fn orch(&self, args: &[&str]) -> Exec {
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .arg("remote")
            .args(args)
            .env_clear()
            .env("HOME", self.0.path())
            .env("ORCH_WATCHERS_SERVICE", "0")
            .env("HERDR_SOCKET_PATH", self.state("fake.sock"))
            .env("PATH", self.state(""))
    }

    pub(crate) fn run(&self, args: &[&str]) -> Outcome {
        self.run_with(Redirection::Null, args)
    }

    /// Output and errors go to a file.
    pub(crate) fn run_with(&self, stdin: Redirection, args: &[&str]) -> Outcome {
        let shown = tempfile::NamedTempFile::new().unwrap();
        let process = self
            .orch(args)
            .stdin(stdin)
            .stdout(shown.reopen().unwrap())
            .stderr(Redirection::Merge)
            .start()
            .unwrap();
        let process = Popup(process);
        let status = process.0.wait_timeout(LIMIT).unwrap();
        let text = fs::read_to_string(shown.path()).unwrap();
        Outcome {
            code: status
                .unwrap_or_else(|| panic!("still runs: {text}"))
                .code(),
            text,
        }
    }

    pub(crate) fn start(&self, marker: &str) -> Server {
        self.start_with(&[], marker)
    }

    pub(crate) fn start_with(&self, args: &[&str], marker: &str) -> Server {
        let (mut screen, slave) = terminal();
        let same = || slave.try_clone().unwrap();
        let process = self
            .orch(&["--local", "--port", "0"])
            .args(args)
            .stdin(same())
            .stdout(same())
            .stderr(same())
            .start()
            .unwrap();
        let process = Popup(process);
        let shown = picture(&mut screen, marker.as_bytes());
        Server {
            process,
            shown,
            _screen: screen,
        }
    }
}

impl Server {
    pub(crate) fn signal(&self, signal: Signal) {
        let pid = Pid::from_raw(self.process.0.pid().try_into().unwrap());
        kill_process(pid.unwrap(), signal).unwrap();
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.process.0.wait_timeout(LIMIT).unwrap().is_some()
    }
}
