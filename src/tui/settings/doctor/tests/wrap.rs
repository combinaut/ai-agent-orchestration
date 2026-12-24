use super::*;

#[test]
fn wrapped_entries_scroll_highlight_click_and_filter() {
    let (mut app, _home) = fixture();
    let checks = [
        ("Watchers", "Restart the missing or stale watchers (context, workers, hog, balance, host, audit, pulls, todo, answers, inbox)."),
        ("Bindings", "12 stale or invalid bindings. Ask their owners to rebind."),
        ("Herdr Codex integration", "Herdr's Codex integration is missing. Codex workers get no warning when their memory is full."),
        ("Install", "This copy is on branch trial, not main, so it cannot be updated here."),
        ("codex models", "models.codex_worker → gpt-6.1-terra (the CLI names this successor). models.codex_smart → gpt-6.2-sol (newer listed generation in the tier)."),
        ("claude version", "Verify the claude installation, updater and release source. (unexpected value)"),
    ];
    app.doctor.checks = checks
        .into_iter()
        .map(|(n, m)| check(n, Finding::bad(m).with_repair(Repair::Watchers)))
        .chain([check("Settings", Finding::good("Settings resolve."))])
        .collect();
    for width in [94u16, 80, 44] {
        let screen = picture(&mut app, width, 24);
        let prefix = if width < 72 { 0 } else { 23 };
        for line in screen.lines().filter(|l| {
            l.contains("watchers (") || l.contains("answers,") || l.contains("Ask their")
        }) {
            let page = &line[line.char_indices().nth(prefix).map_or(0, |(i, _)| i)..];
            assert!(
                page.starts_with("   ") && !page.starts_with("    "),
                "{width}: {page:?}"
            );
            assert!(
                page.chars().count() < usize::from(width) - prefix,
                "{width}: {page:?}"
            );
        }
    }
    for _ in 0..6 {
        app.browse(Key::Down).unwrap();
    }
    let scrolled = picture(&mut app, 80, 14);
    assert!(
        scrolled.contains("▸ claude version") && scrolled.contains("(unexpected value)"),
        "{scrolled}"
    );
    click_action(&mut app, MouseButton::Left, Button::Fix(6));
    assert!(app.doctor.mode == Mode::Preview);
    app.browse(Key::Esc).unwrap();
    app.browse(Key::Char('/')).unwrap();
    assert!(app.query.is_some());
    app.event(&crossterm::event::Event::Key(Key::Esc.into()));
    assert!(app.doctor_open());
}

#[test]
fn manual_entries_have_no_fix_button_and_ignore_enter() {
    let (mut app, _home) = fixture();
    app.doctor.checks = vec![
        check("Bindings", Finding::bad("12 stale or invalid bindings.")),
        check("Install", Finding::bad("This copy is on branch trial.")),
    ];
    let screen = picture(&mut app, 94, 20);
    assert!(!screen.contains("[ Fix ]") && !screen.contains("[ Fix all ]"), "{screen}");
    assert!(!screen.contains("Enter fix") && !screen.contains("f fix all"), "{screen}");
    assert!(app.hits.iter().all(|(_, hit)| !matches!(hit, super::super::super::Hit::Doctor(_))));
    app.browse(Key::Char('f')).unwrap();
    app.browse(Key::Down).unwrap();
    app.browse(Key::Enter).unwrap();
    assert!(app.doctor.mode == Mode::Overview);

    app.doctor.checks.insert(
        0,
        check("Watchers", Finding::bad("Missing.").with_repair(Repair::Watchers)),
    );
    app.doctor.index = 2;
    let mixed = picture(&mut app, 94, 20);
    assert!(mixed.contains("[ Fix all ]") && mixed.contains("[ Fix ]"), "{mixed}");
    assert!(!mixed.contains("Enter fix") && mixed.contains("f fix all"), "{mixed}");
    app.browse(Key::Enter).unwrap();
    assert!(app.doctor.mode == Mode::Overview);
    app.browse(Key::Char('f')).unwrap();
    assert!(app.doctor.mode == Mode::Preview);
    let preview = picture(&mut app, 94, 20);
    assert!(preview.contains("Watchers") && preview.contains("Manual:"), "{preview}");
}
