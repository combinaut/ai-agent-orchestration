pub(crate) fn is_query(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    let mut depth = 0usize;
    let mut started = false;
    while let Some(c) = chars.next() {
        match c {
            '#' => {
                chars.by_ref().find(|c| matches!(c, '\n' | '\r'));
            }
            '"' if started && skip_string(&mut chars) => (),
            '{' | '(' if started || c == '{' => {
                started = true;
                depth += 1;
            }
            '}' | ')' if depth > 0 => depth -= 1,
            ',' | '\u{feff}' | ' ' | '\t' | '\r' | '\n' => (),
            '"' => return false,
            _ if depth > 0 => (),
            _ if (c.is_ascii_alphabetic() || c == '_') && valid_name(c, &mut chars, started) => {
                started = true;
            }
            _ => return false,
        }
    }
    started && depth == 0
}

fn valid_name(
    first: char,
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    started: bool,
) -> bool {
    let mut name = String::from(first);
    while let Some(c) = chars.next_if(|c| c.is_ascii_alphanumeric() || *c == '_') {
        name.push(c);
    }
    name != "mutation" && (started || matches!(name.as_str(), "query" | "fragment"))
}

fn skip_string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> bool {
    let block = chars.next_if_eq(&'"').is_some();
    if block && chars.next_if_eq(&'"').is_none() {
        return true;
    }
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '"' if !block => return true,
            '"' if chars.next_if_eq(&'"').is_some() && chars.next_if_eq(&'"').is_some() => {
                return true;
            }
            _ => (),
        }
    }
    false
}
