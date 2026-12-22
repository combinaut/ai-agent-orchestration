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
    terminal::picture(&mut master, b"\x1b[?2026l");
    master
        .write_all(format!("{NEXT}{NEXT}").as_bytes())
        .unwrap();
    terminal::picture(&mut master, b"octocat");
    master.write_all(b"\x03").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(exit(&child).success());
}
