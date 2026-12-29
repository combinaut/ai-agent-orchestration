use super::*;
use crate::domain::agents::name_format::NameFormat;
use crate::external::todo::{Config, Files, Store};
use crate::todo::follow::Row;
use ratatui::{Terminal, backend::TestBackend};
use std::time::{Duration, Instant};

fn make_app(files: Files, config: &Config, label: &str) -> App {
    let now = Instant::now();
    let row = Row {
        source: "billing.md".into(),
        heading: "Architect::Billing".into(),
        text: "Ship the invoice fix".into(),
        display: "Ship the invoice fix".into(),
        id: "billing.md\0Ship the invoice fix".into(),
        generation: None,
        paused: false,
    };
    App {
        format: NameFormat::default(),
        store: Store::new(files, config, None, true).unwrap(),
        items: vec![Item {
            row,
            label: label.into(),
            queued: true,
            later: false,
        }],
        index: 0,
        open: 1,
        hidden: 0,
        show: false,
        mode: Mode::List,
        gone: false,
        status: String::new(),
        digits: String::new(),
        last_input: now.checked_sub(Duration::from_secs(10)).unwrap(),
        last_read: now,
        hits: vec![],
        top: 0,
        track: false,
    }
}

fn check_width(files: Files, config: &Config, label: &str, width: u16) {
    let mut app = make_app(files, config, label);
    let mut term = Terminal::new(TestBackend::new(width, 20)).unwrap();
    term.draw(|f| app.paint(f)).unwrap();
    let buf = term.backend().buffer();
    let joined: String = (0..20)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined.contains("Architect::Billing"));
    assert!(
        label.split_whitespace().all(|w| joined.contains(w)),
        "width {width}: word cut in:\n{joined}"
    );
    let rects: Vec<_> = app
        .hits
        .iter()
        .filter_map(|(r, h)| matches!(h, Hit::Select(0)).then_some(*r))
        .collect();
    assert!(rects.len() >= 2, "width {width}: expected wrapped hits");
    let hit = app
        .hits
        .iter()
        .rev()
        .find(|(r, _)| r.contains((rects[1].x + 1, rects[1].y).into()))
        .map(|(_, h)| *h);
    assert!(matches!(hit, Some(Hit::Select(0))));
}

#[test]
fn unlabelled_wait_uses_owner_for_non_agent_targets() {
    let mut item = Item::queued(&serde_json::json!({
        "id": "wait", "architect": "billing.md", "text": "Merge? -> acme/repo#4",
        "at": 1, "answer": "yes"
    }))
    .unwrap();
    assert_eq!(owner(&item, &NameFormat::default()), "billing");
    item.row.text = "Rename a.txt -> b.txt now".into();
    assert_eq!(owner(&item, &NameFormat::default()), "billing");
    item.row.text = "Ship? -> Architect::Billing".into();
    assert_eq!(owner(&item, &NameFormat::default()), "Architect::Billing");
    let queued = Item::queued(&serde_json::json!({
        "id": "wait", "architect": "workspace-w4", "text": "Ship? -> Architect::Billing",
        "heading": "billing", "at": 1, "answer": "yes"
    }))
    .unwrap();
    assert_eq!(owner(&queued, &NameFormat::default()), "billing");
}

#[test]
fn long_todo_wraps_between_words_at_94_80_and_44_cols_and_clicks_hit_second_line() {
    let tmp = tempfile::tempdir().unwrap();
    let config = Config::load().unwrap();
    let label = "Ship the invoice fix now or after the audit? -> answer: after the audit (not delivered yet, queued 11:46: cannot reach Herdr)";
    for width in [94u16, 80, 44] {
        let files = Files {
            status: tmp.path().into(),
            output: tmp.path().into(),
            state: tmp.path().into(),
            queue: tmp.path().into(),
            questions: tmp.path().into(),
        };
        check_width(files, &config, label, width);
    }
}

#[test]
fn oversized_paste_is_rejected_as_a_unit_with_error_visible() {
    let tmp = tempfile::tempdir().unwrap();
    let config = Config::load().unwrap();
    let files = Files {
        status: tmp.path().into(),
        output: tmp.path().into(),
        state: tmp.path().into(),
        queue: tmp.path().into(),
        questions: tmp.path().into(),
    };
    let mut app = make_app(files, &config, "Ship?");
    app.items[0].queued = false;
    app.mode = Mode::Answer(crate::todo::editor::Editor::new(&app.items[0].row));
    let oversized = format!("{}Z", "A".repeat(512));
    app.paste(&oversized);
    assert!(app.status.contains("512"), "{}", app.status);
    let Mode::Answer(ref editor) = app.mode else {
        panic!("expected answer mode");
    };
    assert!(
        editor.entry.is_empty(),
        "entry was truncated: {}",
        editor.entry.len()
    );
}

#[test]
fn box_question_only_offers_focus() {
    let tmp = tempfile::tempdir().unwrap();
    let files = Files {
        status: tmp.path().into(),
        output: tmp.path().into(),
        state: tmp.path().into(),
        queue: tmp.path().into(),
        questions: tmp.path().into(),
    };
    let mut app = make_app(files, &Config::load().unwrap(), "Ask");
    app.items[0].queued = false;
    app.items[0].row.text = "Enter to answer in the pane: Which fruit? -> fruit".into();
    assert_eq!(app.footer(), "↑↓ or 1-9 select · Enter focus");
    for key in ['a', 'd', 'r'] {
        app.input(&crossterm::event::Event::Key(Key::Char(key).into()))
            .unwrap();
        assert!(matches!(app.mode, Mode::List));
        assert_eq!(app.status, "Press Enter to answer in the pane");
    }
}

#[test]
fn queued_wait_keeps_its_architect_target() {
    let item = Item::queued(&serde_json::json!({
        "id": "wait", "architect":"workspace-w4", "heading":"workspace-w4.md",
        "text":"Ship? -> Architect::Billing","at":1,"answer":"yes"
    }))
    .unwrap();
    assert_eq!(owner(&item, &NameFormat::default()), "Architect::Billing");
}
