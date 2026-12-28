use super::*;
use ratatui::{Terminal, backend::TestBackend};
use std::fs;

pub(super) fn draw(app: &mut App, width: u16, height: u16) -> String {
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
fn digit_hint_requires_options() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    for (text, shown) in [("# Why", false), ("# Why\n## Options\n1. Yes", true)] {
        fs::write(&path, text).unwrap();
        let mut app = App::new(&path).unwrap();
        assert_eq!(draw(&mut app, 100, 20).contains("1-9 answer"), shown);
    }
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
            .contains("After an answer in a popup session, `d`, `r`, and further answer keys do nothing (first answer wins within the session).")
    );
}
#[test]
fn wrapped_options_and_esc() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    fs::write(
        &path,
        format!("## Options\n1. {}\n9. last choice", "long ".repeat(400)),
    )
    .unwrap();
    let mut app = App::new(&path).unwrap();
    app.view.failed = true;
    check_scrolling(&mut app);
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

fn check_scrolling(app: &mut App) {
    assert!(draw(app, 80, 24).contains("more below"));
    assert!(!draw(app, 24, 8).contains("last choice"));
    assert!(draw(app, 24, 8).contains("↓"));
    for _ in 0..app.view.limit {
        press(app, Key::Down);
    }
    let end = draw(app, 24, 8);
    assert!(end.contains("last choice") && !end.contains("more below"));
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

#[test]
fn full_answer_keeps_validation_visible() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    fs::write(&path, "Why?").unwrap();
    let mut app = App::new(&path).unwrap();
    app.view.failed = true;
    app.mode = Mode::Answer(Input::new("a".repeat(4096)));
    press(&mut app, Key::Enter);
    assert!(draw(&mut app, 80, 12).contains("Answer exceeds 4095 bytes."));
}

#[test]
fn short_panes_show_the_question() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("why.md");
    fs::write(&path, "# Title\n\nWhy?").unwrap();
    let mut app = App::new(&path).unwrap();
    app.view.cache.push((28, "\n   \nTitle\n\nWhy?".into()));
    for height in 1..=4 {
        assert!(draw(&mut app, 30, height).contains("Why?"));
    }
}
