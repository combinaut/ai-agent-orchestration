use regex::Regex;
use std::collections::HashSet;
#[derive(Default)]
struct Markdown {
    quote: bool,
    fence: String,
}
impl Markdown {
    fn visible(&mut self, line: &str, listed: bool) -> bool {
        if line.starts_with('>') {
            self.quote = self.fence.is_empty();
            return false;
        }
        let marker = line
            .chars()
            .next()
            .filter(|c| matches!(c, '~' | '\x60'))
            .map_or(0, |ch| line.chars().take_while(|&c| c == ch).count());
        if !self.fence.is_empty() {
            if line.starts_with(&self.fence) && line[marker..].trim().is_empty() {
                self.fence.clear();
            }
            return false;
        }
        let hashes = line.bytes().take_while(|&c| c == b'#').count();
        let heading = (1..=6).contains(&hashes) && line[hashes..].starts_with(char::is_whitespace);
        if self.quote && !line.is_empty() && !listed && !heading && marker < 3 {
            return false;
        }
        self.quote = false;
        if marker >= 3 {
            self.fence = line[..marker].into();
            return false;
        }
        true
    }
}
fn strip_comments<'a>(
    line: &'a str,
    comment: &Regex,
    hidden: &mut bool,
) -> std::borrow::Cow<'a, str> {
    comment.replace_all(line, |caps: &regex::Captures<'_>| {
        *hidden = !caps[0].ends_with("-->");
        ""
    })
}
fn visible(body: &str, comment: &Regex, list: &Regex, citation: bool) -> Vec<String> {
    let mut md = Markdown::default();
    let mut hidden = false;
    body.lines()
        .filter_map(|line| {
            let mut line = line;
            if hidden {
                line = line.split_once("-->")?.1;
                hidden = false;
            }
            let indented =
                line.starts_with("    ") || line.trim_start_matches(' ').starts_with('\t');
            if citation && indented && md.fence.is_empty() {
                return None;
            }
            let line = if md.fence.is_empty() {
                strip_comments(line, comment, &mut hidden)
            } else {
                line.into()
            };
            let listed = list.is_match(&line);
            let line = list.replace(&line, "");
            let text = line.trim_start();
            if !md.visible(text, listed) {
                return None;
            }
            Some(text.to_owned())
        })
        .collect()
}
pub(crate) fn citation(body: &str) -> Result<Option<String>, String> {
    let [comment, list, ..] = patterns().map_err(|e| e.to_string())?;
    let mut id = None;
    for line in visible(body, &comment, &list, true) {
        let Some(value) = line.strip_prefix("Sweep record:") else {
            continue;
        };
        let value = value.trim();
        if value.starts_with("https://") {
            continue;
        }
        if !crate::domain::reviews::record::lower_hex(value, 64) || id.is_some() {
            return Err("expected one Sweep record: line with a 64-digit lowercase hex id".into());
        }
        id = Some(value.to_owned());
    }
    Ok(id)
}
pub(crate) fn parse(body: &str) -> HashSet<(u64, String)> {
    let Ok([comment, list, dispute, tag, url_pattern]) = patterns() else {
        return HashSet::new();
    };
    visible(body, &comment, &list, false)
        .into_iter()
        .filter_map(|text| {
            let parts = dispute.captures(&text)?;
            let reason = tag.replace_all(&parts[3], "");
            let reason = url_pattern.replace_all(&reason, "$1");
            if !reason.chars().any(char::is_alphanumeric) {
                return None;
            }
            Some((parts[1].parse().ok()?, parts[2].trim().to_owned()))
        })
        .collect()
}
fn patterns() -> Result<[Regex; 5], regex::Error> {
    Ok([
        Regex::new(r"<!--.*?(?:-->|\z)")?,
        Regex::new(r"^\s*(?:[-+*]|[0-9]+[.)])\s+")?,
        Regex::new(r"^Sweep dispute ([0-9]+)/([^:\n]+):[ \t]+(.+)$")?,
        Regex::new(r"<[^>]*>")?,
        Regex::new(r"\[([^]]*)\]\([^)]*\)")?,
    ])
}
