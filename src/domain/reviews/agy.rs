pub(super) fn request(text: &str) -> &str {
    if !text.starts_with("<USER_REQUEST>") {
        return text;
    }
    let Some((body, mut tail)) = text.split_once("\n</USER_REQUEST>") else {
        return "";
    };
    tail = tail.trim_end();
    while !tail.is_empty() {
        let tag_start = tail.trim_start();
        if !tail[..tail.len() - tag_start.len()].ends_with('\n') {
            return "";
        }
        let Some((tag, rest)) = tag_start.strip_prefix('<').and_then(|s| s.split_once('>')) else {
            return "";
        };
        if !tag.starts_with(|c: char| c.is_ascii_uppercase())
            || !tag
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        {
            return "";
        }
        let Some((_, remaining)) = rest.split_once(&format!("</{tag}>")) else {
            return "";
        };
        tail = remaining;
    }
    body.strip_prefix("<USER_REQUEST>\n").unwrap_or_default()
}

pub(super) fn message<'a>(text: &'a str, session: &str) -> Option<&'a str> {
    let raw = if text.starts_with("The following is a <SYSTEM_MESSAGE>") {
        text.split_once('\n')?.1.strip_prefix('\n')?
    } else {
        text
    };
    let header = raw.strip_prefix("<SYSTEM_MESSAGE>\n[Message] timestamp=")?;
    let (time, rest) = header.split_once(&format!(" sender={session} priority="))?;
    let (priority, body) = rest.split_once(" content=")?;
    let body = body.strip_suffix("\n</SYSTEM_MESSAGE>")?;
    if [time, priority]
        .iter()
        .any(|s| s.is_empty() || s.contains(char::is_whitespace))
        || body.contains("\n[Message] timestamp=")
        || body.contains("\n</SYSTEM_MESSAGE>")
    {
        return None;
    }
    Some(body)
}
