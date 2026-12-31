use super::{Duration, FAKE, Home, PermissionsExt, Popup, Screen, Write, fs, terminal};
use crate::DEVICES;
pub(super) fn setup() -> Home {
    let home = Home::new();
    let fake = home.state("tailscale");
    fs::write(&fake, FAKE).unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(home.state("proxy"), "old\n").unwrap();
    fs::write(
        home.state("devices.json"),
        DEVICES.replace("localhost", "mac.demo.ts.net"),
    )
    .unwrap();
    fs::set_permissions(
        home.state("devices.json"),
        fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    home
}

pub(super) struct Guide {
    child: Popup,
    view: Screen,
    master: fs::File,
    pub(super) slave: fs::File,
    pub(super) before: rustix::termios::Termios,
}

impl Guide {
    pub(super) fn start(home: &Home) -> Self {
        let (mut master, slave) = terminal();
        let before = rustix::termios::tcgetattr(&slave).unwrap();
        let same = || slave.try_clone().unwrap();
        let child = Popup(
            home.orch(&["--port", "0"])
                .stdin(same())
                .stdout(same())
                .stderr(same())
                .start()
                .unwrap(),
        );
        let view = Screen::ready(&mut master);
        Self {
            child,
            view,
            master,
            slave,
            before,
        }
    }
    pub(super) fn wait(&mut self, marker: &str) -> String {
        self.view.wait_for(&mut self.master, marker)
    }
    pub(super) fn key(&mut self, k: u8) {
        self.master.write_all(&[k]).unwrap();
    }
    pub(super) fn open(home: &Home) -> Self {
        let mut guide = Self::start(home);
        guide.wait("Yes, replace it");
        guide.key(b'\r');
        guide.wait("Remote is on");
        guide
    }
    pub(super) fn end(&self) -> Option<u32> {
        self.child
            .0
            .wait_timeout(Duration::from_secs(15))
            .unwrap()
            .unwrap()
            .code()
    }
}

#[test]
fn slow_off_restores_the_terminal() {
    let home = setup();
    let g = Guide::open(&home);
    fs::write(
        home.state("tailscale"),
        FAKE.replace("case \"$*\"", "/bin/sleep 0.7\ncase \"$*\""),
    )
    .unwrap();
    let off = home.run(&["off"]);
    assert_eq!(off.code, Some(0), "{}", off.text);
    assert_eq!(g.end(), Some(0));
    crate::terminal::restored(&g.slave, &g.before);
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
}

#[test]
fn off_during_the_identity_check_restores_the_terminal() {
    let home = setup();
    let mut g = Guide::start(&home);
    g.wait("Yes, replace it");
    fs::write(
        home.state("tailscale"),
        FAKE.replace(
            "case \"$*\"",
            "echo ready >busy\nexec /bin/sleep 4\ncase \"$*\"",
        ),
    )
    .unwrap();
    g.key(b'\r');
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while !home.state("busy").exists() {
        assert!(std::time::Instant::now() < until);
        std::thread::yield_now();
    }
    assert_eq!(home.run(&["off"]).code, Some(0));
    assert_eq!(g.end(), Some(0));
    crate::terminal::restored(&g.slave, &g.before);
}
