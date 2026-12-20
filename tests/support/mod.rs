use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::Duration;

pub(crate) const LIMIT: Duration = Duration::from_secs(20);

pub(crate) fn within<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (send, receive) = sync_channel(1);
    thread::spawn(move || {
        let _ = send.send(work());
    });
    receive.recv_timeout(LIMIT).unwrap()
}

pub(crate) fn output(command: &mut Command) -> Output {
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    collect(child)
}

pub(crate) fn collect(child: Child) -> Output {
    within(move || child.wait_with_output().unwrap())
}
