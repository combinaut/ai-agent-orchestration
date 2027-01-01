use super::*;
#[test]
fn teardown_attempts_route_before_stopping_listener_even_on_error() {
    let closed = std::cell::Cell::new(false);
    let result = finish(
        || {
            closed.set(true);
            Err(io::Error::other("off incomplete"))
        },
        || assert!(closed.get()),
    );
    assert!(result.is_err());
}

use super::running::still_paired;
use crate::domain::remote::DeviceName;
#[test]
fn locking_out_the_last_paired_phone_clears_its_confirmation() {
    let first = "Phone 1".parse().unwrap();
    let last: DeviceName = "Phone 2".parse().unwrap();
    let paired = still_paired(Some(last.clone()), [&first, &last].into_iter());
    assert!(paired.is_some());
    let paired = still_paired(paired, std::iter::once(&first));
    assert!(paired.is_none());
}

#[test]
fn expired_name_prompt_explains_how_to_reopen() {
    let (peer, service) = std::os::unix::net::UnixStream::pair().unwrap();
    drop(service);
    let window = control::Window::Attached(peer);
    let error = window
        .ask(control::Request::Issue("Phone".into()))
        .err()
        .unwrap();
    assert!(error.to_string().contains("Esc"));
    assert!(error.to_string().contains("orch remote"));
}
