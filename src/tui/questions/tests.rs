use super::*;
use ratatui::{Terminal, backend::TestBackend};
use std::fs;

fn draw(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| app.draw(f)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .chunks(usize::from(width))
        .map(|row| {
            row.iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn press(app: &mut App, key: Key) {
    app.event(&Event::Key(KeyEvent::from(key)));
}

#[test]
fn escape_closes_and_q_keeps_the_popup_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    fs::write(&path, "# Why").unwrap();
    let mut app = App::new(&path).unwrap();
    for key in ['q', 'Q'] {
        press(&mut app, Key::Char(key));
    }
    assert!(matches!(app.mode, Mode::Browse));
    press(&mut app, Key::Char('r'));
    press(&mut app, Key::Char('q'));
    assert!(matches!(app.mode, Mode::Picker));
    press(&mut app, Key::Esc);
    press(&mut app, Key::Char('1'));
    assert!(matches!(app.mode, Mode::Sent));
    press(&mut app, Key::Esc);
    assert!(matches!(app.mode, Mode::Exit));
}

#[test]
fn sent_answer_disables_dismiss_and_remind() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    fs::write(&path, "# Why").unwrap();
    let mut app = App::new(&path).unwrap();
    press(&mut app, Key::Char('1'));
    for key in ['d', 'r', '2'] {
        press(&mut app, Key::Char(key));
        assert!(matches!(app.mode, Mode::Sent));
    }
    assert_eq!(
        fs::read_to_string(path.with_extension("answer")).unwrap(),
        "1\n"
    );
    assert!(
        include_str!("../../../docs/questions.md")
            .contains("After an answer, `d` and `r` do nothing (first answer wins).")
    );
}
#[test]
fn wrapped_options_and_esc() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    fs::write(
        &path,
        format!("## Options\n1. {}\n9. last choice", "long ".repeat(45)),
    )
    .unwrap();
    let mut app = App::new(&path).unwrap();
    app.view.failed = true;
    assert!(!draw(&mut app, 24, 8).contains("last choice"));
    for _ in 0..app.view.limit {
        press(&mut app, Key::Down);
    }
    assert!(draw(&mut app, 24, 8).contains("last choice"));
    press(&mut app, Key::Char('r'));
    let picker = draw(&mut app, 80, 8);
    assert!(picker.contains("[5] tomorrow 9:00"));
    assert!(!picker.contains("dismiss"));
    press(&mut app, Key::Char('t'));
    press(&mut app, Key::Char('d'));
    press(&mut app, Key::Enter);
    assert_eq!(app.status, reminder::HINT);
    press(&mut app, Key::Esc);
    assert!(matches!(app.mode, Mode::Browse));
    assert!(!path.with_extension("answer").exists());
}
#[test]
fn edited_question_cannot_receive_stale_input() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    fs::write(&path, "## Options\n1. first").unwrap();
    let mut app = App::new(&path).unwrap();
    app.view.failed = true;
    press(&mut app, Key::Char('t'));
    press(&mut app, Key::Char('1'));
    fs::write(&path, "## Options\n1. changed").unwrap();
    assert!(!app.refresh());
    press(&mut app, Key::Enter);
    assert!(!path.with_extension("answer").exists());
    press(&mut app, Key::Esc);
    assert!(app.refresh());
    assert!(
        draw(&mut app, 60, 8)
            .lines()
            .any(|line| line == " 1 changed")
    );
    press(&mut app, Key::Char('1'));
    assert_eq!(
        fs::read_to_string(path.with_extension("answer")).unwrap(),
        "1 \"changed\"\n"
    );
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
    let y = target.y + target.height - 1;
    app.event(&Event::Mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: target.x + 2,
        row: y,
        modifiers: crossterm::event::KeyModifiers::NONE,
    }));
    assert!(path.with_extension("answer").exists());
}

#[test]
fn wrapped_answer_click_hits_second_line_with_and_without_mdcat() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    fs::write(
        &path,
        "## Options\n1. confirm everything twice in a narrow popup",
    )
    .unwrap();
    let mut plain = App::new(&path).unwrap();
    plain.view.failed = true;
    click_line_two_answers(&mut plain, &path, 30);

    fs::remove_file(path.with_extension("answer")).unwrap();
    let mut mdcat = App::new(&path).unwrap();
    mdcat.view.cache.push((
        28,
        ratatui::text::Text::from("1. confirm everything\n   twice in a narrow popup"),
    ));
    click_line_two_answers(&mut mdcat, &path, 30);
}
