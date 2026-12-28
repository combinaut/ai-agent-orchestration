use regex::Regex;
fn dim_after(params: &str, mut dim: bool) -> bool {
    let mut codes = params.split(';');
    while let Some(code) = codes.next() {
        match code {
            "" | "0" | "22" => dim = false,
            "2" => dim = true,
            "38" | "48" | "58" => skip_color(&mut codes),
            _ => {}
        }
    }
    dim
}
fn prompt(s: &str) -> bool {
    s.starts_with(['❯', '!'])
}
fn border(s: &str, named: &Regex) -> bool {
    let s = s.trim_end();
    !s.starts_with(char::is_whitespace)
        && !prompt(s)
        && (s.starts_with("───") || s.ends_with("───") || named.is_match(s))
}
fn line(raw: &str, escape: &Regex, dim: &mut bool) -> (String, String) {
    let mut plain = String::new();
    let mut typed = String::new();
    let mut offset = 0;
    let mut add = |chunk: &str, hidden: bool| {
        plain.push_str(chunk);
        if hidden {
            typed.extend(chunk.chars().map(|_| ' '));
        } else {
            typed.push_str(chunk);
        }
    };
    for part in escape.captures_iter(raw) {
        let Some(code) = part.get(0) else { continue };
        add(&raw[offset..code.start()], *dim);
        offset = code.end();
        if let Some(params) = part.get(1) {
            *dim = dim_after(params.as_str(), *dim);
        }
    }
    add(&raw[offset..], *dim);
    (plain, typed)
}
pub(crate) fn typed(screen: &str) -> Option<String> {
    let escape = Regex::new(
        r"\x1b\[([0-9;:]*)m|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b\[[0-?]*[ -/]*[@-~]|\x1b[@-_]",
    )
    .ok()?;
    let named = Regex::new(r"^─+\s+\S(?:.*\S)?\s+─+$").ok()?;
    let mut dim = false;
    let mut result = None;
    let mut body: Vec<String> = vec![];
    let mut after = false;
    for raw in screen.lines() {
        let (plain, visible) = line(raw, &escape, &mut dim);
        if border(&plain, &named) {
            result = (!body.is_empty())
                .then(|| body.join("\n").trim().to_owned())
                .or(result);
            body.clear();
            after = true;
            continue;
        }
        if after && prompt(&plain) {
            body.push(
                visible
                    .strip_prefix('❯')
                    .unwrap_or(&visible)
                    .trim()
                    .to_owned(),
            );
        } else if !body.is_empty() {
            body.push(visible.trim().to_owned());
        }
        after = false;
    }
    result
}

#[test]
fn composer_input() {
    for (raw, want) in [
        ("❯ \x1b[2mhint", ""),
        ("❯ \x1b[38;2;2;2;2mdraft", "draft"),
        ("! echo", "! echo"),
        ("❯ paste\n  ───", "paste\n───"),
    ] {
        assert_eq!(
            typed(&format!("─ session ─\n{raw}\n───")).as_deref(),
            Some(want)
        );
    }
    assert_eq!(typed("❯ incomplete\n───"), None);
}

fn skip_color(codes: &mut std::str::Split<'_, char>) {
    match codes.next() {
        Some("5") => {
            codes.next();
        }
        Some("2") => {
            codes.nth(2);
        }
        _ => {}
    }
}
