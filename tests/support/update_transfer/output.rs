use super::launch;
use super::{DIRECT, Kit, Stdio, Transfer, Write, command, fs, script, start};
use std::{
    net::Shutdown,
    time::{Duration, Instant},
};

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

fn broken_pipe() -> Stdio {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    writer.into()
}

fn finish(transfer: Transfer, installer: bool) -> Transfer {
    let mut transfer = super::respond(transfer);
    let bytes = fs::read(transfer.kit.file("download")).unwrap();
    transfer.stream.write_all(&bytes).unwrap();
    transfer.stream.shutdown(Shutdown::Write).unwrap();
    transfer.finish(true);
    assert_eq!(fs::read(&transfer.kit.exe).unwrap(), bytes);
    if !installer {
        assert!(transfer.kit.calls().ends_with("refreshed\n"));
    }
    transfer
}

#[test]
fn closed_stderr_does_not_stop_installer() {
    let transfer = start(true, "30", Stdio::piped(), |kit, cmd| {
        script(&kit.file("close"), "exec 2>&-");
        cmd.env("BASH_ENV", kit.file("close"));
    });
    finish(transfer, true);
}

#[test]
fn broken_stderr_pipe_does_not_stop_install() {
    finish(start(true, "30", broken_pipe(), |_, _| {}), true);
}

#[test]
fn broken_stderr_pipe_does_not_stop_update() {
    finish(start(false, "30", broken_pipe(), |_, _| {}), false);
}

#[test]
fn broken_stdout_pipe_does_not_stop_update() {
    let transfer = start(false, "30", Stdio::piped(), |_, cmd| {
        cmd.stdout(broken_pipe());
    });
    finish(transfer, false);
}

#[test]
fn installer_falls_back_to_whole_seconds() {
    let transfer = start(true, "30", Stdio::piped(), |kit, _| {
        script(
            &kit.file("sleep"),
            r#"case "$1" in *.*) exit 1;; esac
echo "$1" >> "$HOME/seconds"
exec /bin/sleep "$1""#,
        );
    });
    let transfer = finish(transfer, true);
    assert!(
        fs::read_to_string(transfer.kit.file("seconds"))
            .unwrap()
            .contains("1\n")
    );
}

#[test]
fn installer_keeps_curl_error_and_exit_code() {
    let kit = Kit::new(DIRECT);
    script(
        &kit.file("curl"),
        r#"for url; do
  if [ "$previous" = -o ]; then output=$url; fi
  previous=$url
done
case "$url" in
  *.sha256) echo checksum > "$output";;
  *) echo "curl: missing asset" >&2; exit 22;;
esac"#,
    );
    let out = command(&kit, true).output().unwrap();
    assert_eq!(out.status.code(), Some(22));
    assert!(String::from_utf8_lossy(&out.stderr).contains("curl: missing asset"));
    assert!(!kit.exe.exists());
    fs::write(&kit.exe, b"old").unwrap();
    let status = command(&kit, true).stderr(broken_pipe()).status().unwrap();
    assert_eq!(status.code(), Some(22));
}

#[test]
fn installer_ignores_length_from_an_interim_response() {
    let (mut master, slave) = super::super::terminal::terminal();
    let mut transfer = start(true, "30", slave.into(), |_, _| {});
    transfer.stream.write_all(b"HTTP/1.1 100 Continue\r\nContent-Length: 12288\r\n\r\nHTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").unwrap();
    assert_mb_only(transfer, &mut master);
}

fn assert_mb_only(mut transfer: Transfer, master: &mut fs::File) {
    let bytes = fs::read(transfer.kit.file("download")).unwrap();
    transfer.stream.write_all(&bytes).unwrap();
    let frame = super::super::terminal::picture(master, b"MB");
    assert!(!frame.contains("integer expression expected"), "{frame:?}");
    assert!(frame.contains("Downloading orch  0 MB"), "{frame:?}");
    assert!(!frame.contains('%'), "{frame:?}");
    transfer.stream.shutdown(Shutdown::Write).unwrap();
    transfer.finish(true);
    assert_eq!(fs::read(&transfer.kit.exe).unwrap(), bytes);
}

#[test]
fn installer_handles_missing_byte_count() {
    let (mut master, slave) = super::super::terminal::terminal();
    let transfer = start(true, "30", slave.into(), |kit, _| {
        script(&kit.file("wc"), "exit 127");
    });
    assert_mb_only(super::respond(transfer), &mut master);
}

#[test]
fn broken_stderr_keeps_update_failure_status() {
    let kit = Kit::new(DIRECT);
    script(&kit.file("download"), "exit 1");
    let status = kit.command("apply").stderr(broken_pipe()).status().unwrap();
    assert_eq!(status.code(), Some(1));
    assert!(!kit.calls().contains("refreshed"));
}
