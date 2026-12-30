use super::{DIRECT, Kit, script};
use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const CURL: &str = r#"
for url; do :; done
case "$url" in
  */releases/latest) echo '{"tag_name":"v99.0.0"}'; exit;;
  *.sha256)
    for arg; do
      if [ "$previous" = -o ]; then output=$arg; fi
      previous=$arg
    done
    ( /usr/bin/shasum -a 256 "$HOME/download" || /usr/bin/sha256sum "$HOME/download" ) > "${output:-/dev/stdout}"
    exit;;
esac
echo $$ > "$HOME/pid"
for arg; do
  shift
  case "$previous:$arg" in
    --max-time:*) set -- "$@" 1;;
    --speed-time:*) set -- "$@" "$STALL";;
    *:=https) set -- "$@" =http;;
    *:https://*) set -- "$@" "$SERVER";;
    *) set -- "$@" "$arg";;
  esac
  previous=$arg
done
exec /usr/bin/curl --no-buffer --noproxy '*' --limit-rate 2048 "$@"
"#;

struct Transfer {
    kit: Kit,
    child: Child,
    stream: TcpStream,
}

impl Drop for Transfer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn launch(installer: bool, stall: &str, stderr: Stdio) -> Transfer {
    let kit = Kit::new(DIRECT);
    let mut bytes = fs::read(kit.file("download")).unwrap();
    bytes.resize(12288, b' ');
    fs::write(kit.file("download"), bytes).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let mut cmd = command(&kit, installer);
    script(&kit.file("curl"), CURL);
    let child = cmd
        .env("STALL", stall)
        .env("SERVER", format!("http://{address}/orch"))
        .stdout(Stdio::null())
        .stderr(stderr)
        .spawn()
        .unwrap();
    let stream = accept(&listener);
    Transfer { kit, child, stream }
}

fn command(kit: &Kit, installer: bool) -> Command {
    if !installer {
        return kit.command("apply");
    }
    fs::remove_file(&kit.exe).unwrap();
    let mut cmd = Command::new("/bin/bash");
    cmd.arg(concat!(env!("CARGO_MANIFEST_DIR"), "/get.sh"))
        .arg("--no-setup")
        .env_clear()
        .env("HOME", kit.dir.path())
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", kit.dir.path().display()),
        );
    cmd
}

fn accept(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut stream = loop {
        match listener.accept() {
            Ok((connection, _)) => break connection,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
            Err(e) => panic!("{e}"),
        }
        assert!(Instant::now() < deadline, "curl did not connect");
        std::thread::park_timeout(Duration::from_millis(10));
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut lines = BufReader::new(&stream);
    let mut line = String::new();
    while lines.read_line(&mut line).unwrap() > 2 {
        line.clear();
    }
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: 12288\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    stream
}

impl Transfer {
    fn finish(&mut self, success: bool) -> String {
        let deadline = Instant::now() + Duration::from_secs(12);
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "transfer did not finish");
            std::thread::park_timeout(Duration::from_millis(10));
        };
        let mut stderr = String::new();
        if let Some(mut pipe) = self.child.stderr.take() {
            pipe.read_to_string(&mut stderr).unwrap();
        }
        assert_eq!(status.success(), success, "{stderr}");
        let pid = fs::read_to_string(self.kit.file("pid")).unwrap();
        let pid = Pid::from_raw(pid.trim().parse().unwrap()).unwrap();
        assert!(test_kill_process(pid).is_err());
        if !success {
            let bin = self.kit.exe.parent().unwrap();
            assert!(
                fs::read_dir(bin)
                    .unwrap()
                    .all(|entry| entry.unwrap().path() == self.kit.exe)
            );
        }
        stderr
    }
}

#[test]
fn slow_transfer_finishes() {
    for installer in [true, false] {
        let mut transfer = launch(installer, "2", Stdio::piped());
        let started = Instant::now();
        let bytes = fs::read(transfer.kit.file("download")).unwrap();
        transfer.stream.write_all(&bytes).unwrap();
        let output = transfer.finish(true);
        assert_eq!(
            output.matches("Downloading orch").count(),
            1,
            "installer={installer}: {output}"
        );
        assert!(!output.contains(['\r', '\x1b']));
        assert!(started.elapsed() > Duration::from_secs(3));
        assert_eq!(fs::read(&transfer.kit.exe).unwrap(), bytes);
    }
}

#[test]
fn stalled_transfer_cleans_up() {
    for installer in [true, false] {
        let mut transfer = launch(installer, "2", Stdio::piped());
        transfer.stream.write_all(b"partial").unwrap();
        let error = transfer.finish(false);
        assert!(error.contains("download stalled"), "{error}");
        assert_eq!(transfer.kit.exe.exists(), !installer);
    }
}

#[test]
fn cancelled_transfer_cleans_up() {
    for signal in [Signal::INT, Signal::TERM, Signal::HUP] {
        cancel(true, signal);
        cancel(false, signal);
    }
}

fn cancel(installer: bool, signal: Signal) {
    let (mut master, slave) = super::terminal::terminal();
    let mut transfer = launch(installer, "30", slave.into());
    transfer.stream.write_all(&[0; 4096]).unwrap();
    if signal == Signal::INT {
        let frame = super::terminal::picture(&mut master, b"MB)");
        assert!(frame.contains("Downloading orch  "), "{frame:?}");
    }
    kill_process(Pid::from_child(&transfer.child), signal).unwrap();
    if signal == Signal::INT {
        super::terminal::picture(&mut master, b"\r\x1b[K");
    }
    transfer.finish(false);
    assert_eq!(transfer.kit.exe.exists(), !installer);
}
