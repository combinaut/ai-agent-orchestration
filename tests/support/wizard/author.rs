use super::*;

#[test]
fn signed_in_github_login_fills_author() {
    use std::io::Write;
    let tmp = home();
    let root = tmp.path();
    fs::write(
        root.join("bin/gh"),
        "#!/bin/sh\ntest \"$*\" = 'api user --jq .login' || exit 1\necho octocat\n",
    )
    .unwrap();
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(b"\r\r\r").unwrap();
    screen.wait_for(&mut master, "octocat");
    master.write_all(b"\x03").unwrap();
    stopped(&mut master, &child);
    assert!(!root.join(".orch/setup/journal/complete").exists());
}
