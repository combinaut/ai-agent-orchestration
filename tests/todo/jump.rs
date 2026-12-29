use super::{follow::follow, run};
use std::{fs, os::unix::fs::PermissionsExt};
use tempfile::tempdir;

#[test]
fn plain_waits_jump_to_owner() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let herdr = home.join("herdr");
    fake_herdr(&herdr);
    fs::create_dir(home.join("status")).unwrap();
    fs::write(
        home.join("status/Kit.md"),
        "## Waits on the user\n- Deploy?\n",
    )
    .unwrap();
    fs::write(
        home.join("status/workspace-w4.md"),
        "## Waits on the user\n- Ship?\n",
    )
    .unwrap();
    run(home);
    assert!(
        fs::read_to_string(home.join("output"))
            .unwrap()
            .contains("## billing <!-- workspace-w4.md -->")
    );
    custom_heading(home);
    assert!(follow(home, b"1\n").contains("focused Kit (removed)"));
    assert!(follow(home, b"1\n").contains("focused billing (removed)"));
    let calls = fs::read_to_string(home.join("calls")).unwrap();
    assert!(
        calls.contains("agent focus Kit") && calls.contains("agent focus billing"),
        "{calls}"
    );
}

fn custom_heading(home: &std::path::Path) {
    let out = super::command(home)
        .env("ORCH_ARCHITECT_NAME_FORMAT", ">>{name}")
        .env("ORCH_ARCHITECT_NAME_SEPARATOR", "/")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(
        fs::read_to_string(home.join("output"))
            .unwrap()
            .contains("## >>Billing <!-- workspace-w4.md -->")
    );
}

#[test]
fn dismissed_output_hides_escapes() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::write(home.join("output"), "## Kit.md\n- Bad \x1b[2K?\n").unwrap();
    fs::write(
        home.join("state"),
        r#"{"dismissed":["Kit.md\u0000Bad \u001b[2K?"]}"#,
    )
    .unwrap();
    let empty = follow(home, b"");
    assert!(
        !empty.contains("\x1b[2K") && empty.contains("Nothing waits on you."),
        "{empty:?}"
    );
}

fn fake_herdr(herdr: &std::path::Path) {
    fs::write(
        herdr,
        r#"#!/bin/sh
echo "$*" >> "$HOME/calls"
title=Architect::Billing
if [ -n "$ORCH_ARCHITECT_NAME_FORMAT" ]; then title='>>Billing'; fi
[ "$2" != list ] || printf '%s\n' '{"result":{"agents":[
    {"workspace_id":"w1","name":"Kit","tokens":{"role":"architect"}},
    {"workspace_id":"w4","name":"billing","terminal_title_stripped":"'"$title"'","tokens":{"role":"architect"}}
]}}'
"#,
    )
    .unwrap();
    fs::set_permissions(herdr, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn live_question_jumps_without_answering_or_removing() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fake_herdr(&home.join("herdr"));
    let live = "## workspace-w4.md\n- Enter to answer in the pane: Ship? -> billing\n";
    fs::write(home.join("output"), live).unwrap();
    let screen = follow(home, b"a\n");
    assert!(
        screen.contains("focused billing") && !screen.contains("a answer"),
        "{screen}"
    );
    assert_eq!(fs::read_to_string(home.join("output")).unwrap(), live);
}
