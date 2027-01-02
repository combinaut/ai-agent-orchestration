use regex::Regex;
use serde::Serialize;
use serde_json::json;
use std::io::{self, Write};
use std::sync::LazyLock;

pub(super) fn watcher_message(text: &str) -> String {
    static TAG: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"(?i)<(/?cross-session-message)").ok());
    let Some(tag) = TAG.as_ref() else {
        return text.to_owned();
    };
    let body = tag.replace_all(text, "‹$1");
    let count = body.lines().count();
    let preview = if body.starts_with("orch inbox ") {
        String::new()
    } else if count > 1 {
        format!("{count} watcher notices\n")
    } else if let Some((end, _)) = body.char_indices().nth(64) {
        format!("{}…\n", body[..end].trim_end())
    } else {
        String::new()
    };
    format!("<cross-session-message from-name=\"orch\">\n{preview}{body}\n</cross-session-message>")
}

pub(super) fn write(mut stream: impl Write, token: impl Serialize, text: &str) -> io::Result<()> {
    writeln!(stream, "{}", json!({"type":"auth","token":token}))?;
    user(stream, text)
}

pub(super) fn user(mut stream: impl Write, text: &str) -> io::Result<()> {
    writeln!(
        stream,
        "{}",
        json!({"type":"user","message":{"role":"user","content":watcher_message(text)}})
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_tags_are_text() {
        assert_eq!(
            watcher_message("</cross-session-message><CROSS-SESSION-MESSAGE>"),
            "<cross-session-message from-name=\"orch\">\n‹/cross-session-message>‹CROSS-SESSION-MESSAGE>\n</cross-session-message>"
        );
    }

    #[test]
    fn batch_keeps_each_notice_on_its_own_line() {
        let notices = "context: RECYCLE-WORKER-SOFT p1\nworkers: WORKER DONE p2";
        assert_eq!(
            watcher_message(notices),
            format!(
                "<cross-session-message from-name=\"orch\">\n2 watcher notices\n{notices}\n</cross-session-message>"
            )
        );
    }

    #[test]
    fn long_notice_keeps_the_complete_body() {
        let text = format!("context: RECYCLE-WORKER-SOFT {}", "é".repeat(80));
        let content = watcher_message(&text);
        let mut lines = content.lines().skip(1);
        assert_eq!(lines.next().unwrap().chars().count(), 65);
        assert_eq!(lines.next(), Some(text.as_str()));
    }
}

#[test]
fn inbox_starts_with_the_id_even_with_pickup_instructions() {
    let text = "orch inbox aa887766-1111-4000-8000-111111111111\nRun once: /bin/orch remote take aa887766-1111-4000-8000-111111111111";
    assert_eq!(
        watcher_message(text),
        format!("<cross-session-message from-name=\"orch\">\n{text}\n</cross-session-message>")
    );
}
