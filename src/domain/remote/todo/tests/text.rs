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
