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
pub(super) fn parse(body: &str) -> HashSet<(u64, String)> {
    let Ok([comment, list, dispute, tag, url_pattern]) = patterns() else {
        return HashSet::new();
    };
    let mut md = Markdown::default();
    comment
        .replace_all(body, "")
        .lines()
        .filter_map(|line| {
            let listed = list.is_match(line);
            let line = list.replace(line, "");
            let text = line.trim_start();
            if !md.visible(text, listed) {
                return None;
            }
            let parts = dispute.captures(text)?;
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
        Regex::new(r"(?s)<!--.*?(?:-->|\z)")?,
        Regex::new(r"^\s*(?:[-+*]|[0-9]+[.)])\s+")?,
        Regex::new(r"^Sweep dispute ([0-9]+)/([^:\n]+):[ \t]+(.+)$")?,
        Regex::new(r"<[^>]*>")?,
        Regex::new(r"\[([^]]*)\]\([^)]*\)")?,
    ])
}
