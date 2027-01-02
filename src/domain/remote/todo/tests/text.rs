use super::*;

fn asked(text: &str) -> TodoItem {
    let rows = [row("a.md", "Harbor", text, text)];
    let (fmt, empty) = (NameFormat::default(), HashSet::new());
    project(&empty_inputs(&rows, &[], &empty, &fmt))
        .questions
        .remove(0)
}

#[test]
fn a_cut_title_brings_the_whole_text_cleaned_and_bounded() {
    let question = " Should we ship?";
    let long = format!("{}{question}", "a".repeat(400 - question.len()));
    let item = asked(&long);
    assert_eq!(item.title.chars().count(), MAX_TITLE);
    assert_eq!(item.text.as_deref(), Some(long.as_str()));

    let token = format!("ghp_{}", "a1".repeat(18));
    let secret = format!("{} {token} /home/owner/plan.md done?", "word ".repeat(40));
    let text = asked(&secret).text.unwrap();
    assert!(text.ends_with("[hidden] plan.md done?"), "{text}");

    let text = asked(&"b".repeat(MAX_TEXT + 1)).text.unwrap();
    assert_eq!(text, format!("{}…", "b".repeat(MAX_TEXT - 1)));
    for whole in ["Ship?".to_owned(), "c".repeat(MAX_TITLE)] {
        assert_eq!(asked(&whole).text, None);
    }
}

fn shared(snapshot: &TodoSnapshot) -> Vec<(bool, bool)> {
    [&snapshot.merges, &snapshot.questions, &snapshot.stuck]
        .into_iter()
        .flatten()
        .map(|item| (item.text.is_some(), item.text_on_mac))
        .collect()
}

#[test]
fn texts_share_one_budget_of_sent_bytes_in_list_order() {
    let long = |letter: &str| letter.repeat(MAX_TEXT);
    let quotes = long("\"");
    let merge = format!("{} -> https://github.com/example/shop/pull/214", long("m"));
    let mut texts = vec![quotes; 15];
    texts.extend([
        long("a"),
        long("b"),
        "c".repeat(MAX_TITLE + 1),
        "Ship?".into(),
    ]);
    texts.push(merge);
    let rows: Vec<_> = texts.iter().map(|t| row("a.md", "Harbor", t, t)).collect();
    let stuck = [StuckInput {
        key: "pane".into(),
        name: long("s"),
        owner: "Harbor".into(),
        reason: StuckReason::Waiting,
        minutes: None,
    }];
    let (fmt, empty) = (NameFormat::default(), HashSet::new());
    let snapshot = project(&empty_inputs(&rows, &stuck, &empty, &fmt));

    let (whole, on_mac, short) = ((true, false), (false, true), (false, false));
    let mut expected = vec![whole; 16];
    expected.extend([on_mac, on_mac, whole, short, on_mac]);
    assert_eq!(shared(&snapshot), expected);
    assert_eq!(snapshot.questions[15].title.chars().count(), MAX_TITLE);
    let sent: usize = [&snapshot.merges, &snapshot.questions, &snapshot.stuck]
        .into_iter()
        .flatten()
        .filter_map(|item| item.text.as_ref())
        .map(|text| serde_json::to_string(text).unwrap().len())
        .sum();
    assert!(sent <= MAX_TEXT_BYTES, "{sent}");
}

#[test]
fn structured_answer_keeps_recommendation_and_case() {
    let text = "Ask: Which day? | Why: Most trips start later. [1: Today] [2: Tomorrow] [pick: 2] -> Architect::Travel";
    let mut wait = super::row(
        "workspace-w1.md",
        "Architect::Travel <!-- workspace-w1.md -->",
        text,
        text,
    );
    wait.generation = Some(1.into());
    let list = super::project(&super::empty_inputs(
        &[wait],
        &[],
        &HashSet::default(),
        &NameFormat::default(),
    ));
    let item = &serde_json::to_value(list).unwrap()["questions"][0];
    assert_eq!(item["title"], "Which day?");
    assert_eq!(item["owner"], "Travel");
    assert_eq!(item["answer"]["pick"], 2);
    assert_eq!(item["answer"]["why"], "Most trips start later.");
}
