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
    pub(super) fn screen(&self) -> &vt100::Screen {
        self.view.screen()
    }
    pub(super) fn start(home: &Home) -> Self {
        Self::launch(home.orch(&["--port", "0"]))
    }
    pub(super) fn launch(command: subprocess::Exec) -> Self {
        let (mut master, slave) = terminal();
        let before = rustix::termios::tcgetattr(&slave).unwrap();
        let same = || slave.try_clone().unwrap();
        let command = command.stdin(same()).stdout(same()).stderr(same());
        let child = Popup(command.start().unwrap());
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
    pub(super) fn select_replace(&mut self) {
        self.wait("Yes, replace it");
        self.master.write_all(b"\x1b[B").unwrap();
        self.wait("› Yes, replace it");
    }
    pub(super) fn open(home: &Home) -> Self {
        let mut guide = Self::start(home);
        guide.select_replace();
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
    g.select_replace();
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

#[test]
fn replacement_defaults_to_no() {
    let home = setup();
    let mut g = Guide::start(&home);
    assert!(g.wait("Yes, replace it").contains("› No"));
    g.key(b'\r');
    assert_eq!(g.end(), Some(0));
    assert!(!home.state("pid").exists());
}

fn shrink(g: &mut Guide) {
    use rustix::termios::{Winsize, tcsetwinsize};
    tcsetwinsize(
        &g.slave,
        Winsize {
            ws_row: 6,
            ws_col: 30,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    g.wait("Make the window bigger");
}

#[test]
fn hidden_choices_ignore_enter() {
    let home = setup();
    let mut g = Guide::start(&home);
    g.select_replace();
    shrink(&mut g);
    g.master.write_all(b"\rqq").unwrap();
    assert_eq!(g.end(), Some(0));
    assert!(!home.state("pid").exists());
}

#[test]
fn hidden_name_cancels_without_stopping() {
    let home = setup();
    let mut g = Guide::open(&home);
    g.key(b'a');
    g.wait("Tab back");
    shrink(&mut g);
    g.master.write_all(b"xq\x03").unwrap();
    assert_eq!(g.end(), Some(0));
}

#[test]
fn status_errors_warn_on_the_third_and_recover_with_the_same_child() {
    let home = setup();
    let mut g = Guide::open(&home);
    let pid = fs::read_to_string(home.state("pid")).unwrap();
    let steps = r"
if [ ! -f slow ]; then echo yes >slow; exec /bin/sleep 6; fi
if [ ! -f failed ]; then echo yes >failed; exit 1; fi
if [ ! -f unreadable ]; then echo yes >unreadable; echo broken; exit; fi
";
    let fake = FAKE.replace("read -r target", &format!("{steps}read -r target"));
    fs::write(home.state("tailscale"), fake).unwrap();
    g.wait("Cannot check the private route");
    assert!(home.state("unreadable").exists());
    g.wait("Remote is on");
    assert_eq!(fs::read_to_string(home.state("pid")).unwrap(), pid);
    g.stop_sharing();
    assert_eq!(g.end(), Some(0));
}

#[test]
fn hidden_retry_cannot_reopen_a_route() {
    let home = setup();
    let mut g = Guide::open(&home);
    let pid = fs::read_to_string(home.state("pid")).unwrap();
    fs::write(home.state("proxy"), "free\n").unwrap();
    g.wait("route changed");
    shrink(&mut g);
    g.master.write_all(b"rq").unwrap();
    assert_eq!(g.end(), Some(0));
    assert_eq!(fs::read_to_string(home.state("pid")).unwrap(), pid);
}
#[path = "shutdown.rs"]
pub(super) mod shutdown;
