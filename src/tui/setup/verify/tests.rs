use super::*;

#[test]
fn a_full_check_batch_keeps_completed_rows_and_names_the_pending_check() {
    let mut app = crate::tui::setup::tests::configured_wizard(
        "providers.enabled=['claude','codex','gemini']",
        false,
    );
    app.form.detected.found[2] = true;
    let mut facts = Facts::default();
    facts.settings.herdr = true;
    let mut verify = Verification::new(&app, &facts);
    assert_eq!(verify.tasks.len(), 6);
    assert!(verify.rows()[0].contains("Checking Herdr"));
    let (send, recv) = sync_channel(verify.tasks.len() + 1);
    for i in 1..verify.tasks.len() {
        send.try_send(Update::Check(
            i,
            DoneCheck::good(format!("check {i} complete")),
        ))
        .unwrap();
    }
    assert!(drain(&mut verify, &recv).unwrap().is_pending());
    assert!(verify.rows()[0].contains("Checking Herdr"));
    assert!(verify.rows().contains(&"✔ check 5 complete".into()));
    send.try_send(Update::Check(0, DoneCheck::good("Herdr complete")))
        .unwrap();
    send.try_send(Update::Chrome(None)).unwrap();
    assert_eq!(drain(&mut verify, &recv).unwrap(), Poll::Ready(None));
}

#[test]
fn absent_tools_have_install_commands_and_no_login_steps() {
    let mut app = crate::tui::setup::tests::configured_wizard(
        "providers.enabled=['claude','gemini','pi']",
        false,
    );
    let facts = Facts::default();
    let verify = Verification::new(&app, &facts);
    verify.show_done(&mut app, &facts, vec![]);
    let rows = app.finish.join("\n");
    for name in ["Gemini (agy)", "pi"] {
        assert!(rows.contains(&format!("{name} is not installed")), "{rows}");
    }
    assert!(rows.contains("antigravity.google/cli/install.sh"));
    assert!(rows.contains("pi.dev/install.sh"));
    assert!(!rows.contains("Antigravity's first-run"));
    assert!(!app.logins.iter().any(|step| step.program == "agy"));
}
