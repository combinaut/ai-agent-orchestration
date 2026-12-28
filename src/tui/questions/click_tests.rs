use super::{tests::draw, *};
use std::fs;

fn click_row(app: &mut App, row: u16) {
    app.event(&Event::Mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: 2,
        row,
        modifiers: crossterm::event::KeyModifiers::NONE,
    }));
}

fn click_line_two_answers(app: &mut App, path: &Path, width: u16) {
    let frame = draw(app, width, 18);
    let hits: Vec<_> = app
        .view
        .hits
        .iter()
        .filter_map(|(r, id)| (*id == '1').then_some(*r))
        .collect();
    assert!(
        hits.iter().map(|r| r.height).sum::<u16>() >= 2,
        "expected wrapped hit:\n{frame}\nhits={hits:?}"
    );
    let target = hits.last().unwrap();
    click_row(app, target.y + target.height - 1);
    assert!(path.with_extension("answer").exists());
}

fn check_mdcat_wrapped_clicks(path: &Path, label: &str, width: u16) {
    let mut mdcat = App::new(path).unwrap();
    let inner = usize::from(width.saturating_sub(2).max(1));
    let lines: Vec<String> = crate::domain::todo::follow::wrap(label, inner)
        .into_iter()
        .enumerate()
        .map(|(i, s)| format!("{}{s}", if i == 0 { "1. " } else { "   " }))
        .collect();
    assert!(lines.len() >= 3, "expected 3+ lines at {width}: {lines:?}");
    let cached = ratatui::text::Text::from(lines.join("\n"));
    mdcat.view.cache.push((width - 2, cached));
    let frame = draw(&mut mdcat, width, 18);
    let top = mdcat
        .view
        .hits
        .iter()
        .find(|(_, id)| *id == '1')
        .unwrap()
        .0
        .y;
    for offset in [1u16, 2] {
        click_row(&mut mdcat, top + offset);
        assert!(
            path.with_extension("answer").exists(),
            "width {width} line {}:\n{frame}",
            offset + 1
        );
        fs::remove_file(path.with_extension("answer")).unwrap();
        mdcat.mode = Mode::Browse;
    }
}

#[test]
fn wrapped_answer_click_hits_second_line_with_and_without_mdcat() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    let words = "confirm everything twice in a narrow popup ".repeat(5);
    let label = words.trim_end();
    fs::write(&path, format!("## Options\n1. {label}")).unwrap();
    for width in [94u16, 80, 44] {
        let mut plain = App::new(&path).unwrap();
        plain.view.failed = true;
        click_line_two_answers(&mut plain, &path, width);
        fs::remove_file(path.with_extension("answer")).unwrap();
        check_mdcat_wrapped_clicks(&path, label, width);
    }
}

#[test]
fn non_option_lines_below_option_are_not_clickable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    fs::write(&path, "## Options\n1. yes\n2. no\nI recommend option 1.").unwrap();
    let mut plain = App::new(&path).unwrap();
    plain.view.failed = true;
    let plain_frame = draw(&mut plain, 80, 12);
    let plain_idx = plain_frame
        .lines()
        .position(|l| l.contains("recommend"))
        .unwrap();
    click_row(&mut plain, u16::try_from(plain_idx).unwrap());
    assert!(!path.with_extension("answer").exists(), "{plain_frame}");

    for body in [
        "1. yes\n2. no\nI recommend option 1 because it is safer.",
        "1. yes\n2. no\n   I recommend option 1 because it is safer.",
        "1. yes\n2. no\n10. something else",
        "1. yes\n2. no\nno other choice",
    ] {
        let mut app = App::new(&path).unwrap();
        app.view.cache.push((78, ratatui::text::Text::from(body)));
        let frame = draw(&mut app, 80, 12);
        let idx = frame
            .lines()
            .position(|l| l.contains("recommend") || l.contains("10.") || l.contains("no other"))
            .unwrap();
        click_row(&mut app, u16::try_from(idx).unwrap());
        assert!(!path.with_extension("answer").exists(), "{body}\n{frame}");
    }
}
