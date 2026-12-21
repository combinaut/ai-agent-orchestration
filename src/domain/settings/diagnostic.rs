use toml::de::Error;

pub(super) fn diagnostic(text: &str, error: &Error) -> String {
    let Some(span) = error.span() else {
        return error.message().into();
    };
    let (reason, position) = detail(text, error.message(), span.start);
    let before = text.get(..position).unwrap_or_default();
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        + 1;
    let location = if position >= text.len() {
        "end of document".into()
    } else {
        format!("line {line}, column {column}")
    };
    format!("{reason} (at {location})")
}

fn detail(text: &str, message: &str, start: usize) -> (String, usize) {
    let before = text.get(..start).unwrap_or_default();
    let line = before.rsplit('\n').next().unwrap_or_default().trim_start();
    let rest = text.get(start..).unwrap_or_default();
    if message == "duplicate key" {
        return duplicate(before, line, rest, start);
    }
    if message.starts_with("missing escaped value") {
        return (
            "Unescaped '\\' in a string".into(),
            start + rest.chars().next().map_or(0, char::len_utf8),
        );
    }
    let reason = match message {
        m if m.starts_with("unquoted keys cannot be empty") => {
            "Invalid initial character for a key part"
        }
        m if m.starts_with("invalid multi-line") => "Unterminated string",
        m if m.contains("expected `]`") => bracket(line, before),
        m if m.starts_with("key with no value") => return missing_value(line, start),
        m if m.starts_with("invalid basic string") || m.starts_with("invalid literal string") => {
            "Unterminated string"
        }
        m if m.starts_with("unexpected key or value") => {
            "Expected newline or end of document after a statement"
        }
        m if m.starts_with("invalid date") => "Invalid date or datetime",
        m if m.contains("invalid value") || m.starts_with("string values must be quoted") => {
            "Invalid value"
        }
        _ => message,
    };
    (reason.into(), start)
}

fn missing_value(line: &str, start: usize) -> (String, usize) {
    if line.starts_with('\0') {
        return ("Invalid statement".into(), start - line.len());
    }
    let key = line.trim_end();
    if key.starts_with(['"', '\'']) && !key[1..].ends_with(&key[..1]) {
        return ("Unterminated string".into(), start);
    }
    ("Expected '=' after a key in a key/value pair".into(), start)
}

fn bracket(line: &str, before: &str) -> &'static str {
    if line.starts_with('[') && !line.contains('=') {
        return "Expected ']' at the end of a table declaration";
    }
    if before.trim_end().ends_with([',', '[']) {
        "Invalid value"
    } else {
        "Unclosed array"
    }
}

fn duplicate(before: &str, line: &str, rest: &str, start: usize) -> (String, usize) {
    if line == "["
        && let Some((key, _)) = rest.split_once(']')
    {
        let scalar = toml::de::DeTable::parse(before.trim_end_matches('['))
            .ok()
            .is_some_and(|table| {
                table
                    .get_ref()
                    .get(key)
                    .is_some_and(|v| !v.get_ref().is_table())
            });
        let reason = if scalar {
            "Cannot overwrite a value".into()
        } else {
            format!("Cannot declare ('{key}',) twice")
        };
        return (reason, start + key.len());
    }
    let assignment = rest.lines().next().unwrap_or_default().trim_end();
    ("Cannot overwrite a value".into(), start + assignment.len())
}
