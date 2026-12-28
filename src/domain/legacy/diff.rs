use super::{Error, Result, Rules};
use similar::{Algorithm, DiffTag, capture_diff_slices_deadline};
use std::fmt::Write;

fn unquote(raw: &str) -> String {
    let Some(body) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return raw.split('\t').next().unwrap_or_default().to_owned();
    };
    let mut bytes = body.bytes();
    let mut result = Vec::new();
    while let Some(c) = bytes.next() {
        result.push(if c == b'\\' { escape(&mut bytes) } else { c });
    }
    String::from_utf8_lossy(&result).into_owned()
}
fn escape(bytes: &mut std::str::Bytes<'_>) -> u8 {
    match bytes.next().unwrap_or(b'\\') {
        b'n' => 10,
        b't' => 9,
        b'r' => 13,
        b'a' => 7,
        b'b' => 8,
        b'f' => 12,
        b'v' => 11,
        first @ b'0'..=b'3' => {
            let mut digits = bytes.clone();
            let code = [
                first,
                digits.next().unwrap_or_default(),
                digits.next().unwrap_or_default(),
            ];
            let Ok(n) = u8::from_str_radix(&String::from_utf8_lossy(&code), 8) else {
                return first;
            };
            *bytes = digits;
            n
        }
        c => c,
    }
}
pub(crate) struct Hits<'a> {
    pub(crate) text: String,
    rules: &'a Rules,
}
impl<'a> Hits<'a> {
    pub(crate) fn new(rules: &'a Rules) -> Self {
        Self {
            text: String::new(),
            rules,
        }
    }
    pub(crate) fn diff(&mut self, raw: &str) -> Result<()> {
        let mut path = String::new();
        let mut hunk = false;
        for line in raw.split('\n') {
            if line.starts_with("diff --git ") {
                path.clear();
                hunk = false;
                continue;
            }
            if !hunk && let Some(name) = line.strip_prefix("+++ ") {
                path = unquote(name).strip_prefix("b/").unwrap_or_default().into();
            }
            if line.starts_with("@@") {
                hunk = true;
            }
            if hunk
                && !path.is_empty()
                && let Some(text) = line.strip_prefix('+')
            {
                self.add(&path, [text])?;
            }
        }
        Ok(())
    }
    pub(crate) fn add<'b>(
        &mut self,
        path: &str,
        lines: impl IntoIterator<Item = &'b str>,
    ) -> Result<usize> {
        let selected = self.rules.select(path);
        let mut count = 0;
        for text in lines {
            count += 1;
            let Some(kind) = selected.classify(text) else {
                continue;
            };
            if self.text.len() + kind.len() + path.len() + text.len() + 10 > 16 * 1024 * 1024 {
                return Err(Error::Invalid("scan output exceeds 16 MiB".into()));
            }
            let _ = writeln!(self.text, "{kind:<6} {path}: {text}");
        }
        Ok(count)
    }
}

pub(crate) fn inserted<'a>(path: &str, old: &str, new: &'a str) -> Result<Vec<&'a str>> {
    let old: Vec<_> = old.split_terminator('\n').collect();
    let new: Vec<_> = new.split_terminator('\n').collect();
    if old.len().max(new.len()) > 5000 {
        return Err(Error::Invalid(format!(
            "{path} has over 5000 lines and no patch"
        )));
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
    let ops = capture_diff_slices_deadline(Algorithm::Myers, &old, &new, Some(deadline));
    let changes: Vec<_> = ops.iter().filter(|op| op.tag() != DiffTag::Equal).collect();
    if changes
        .iter()
        .map(|op| op.new_range().len() + op.old_range().len())
        .sum::<usize>()
        > 1000
    {
        return Err(Error::Invalid(
            "more than 1000 changed lines and no patch".into(),
        ));
    }
    Ok(changes
        .into_iter()
        .flat_map(|op| new[op.new_range()].iter().copied())
        .collect())
}

#[test]
fn quoted_utf8_and_only_additions() {
    let rules = Rules::parse(r#"[{"kind":"JS","paths":["**"]}]"#, "")
        .unwrap()
        .unwrap();
    let mut hits = Hits::new(&rules);
    hits.diff("diff --git a/a b/b\n+++ \"b/\\303\\251\"\n@@ -1 +1 @@\n-old\n+new\r\n context")
        .unwrap();
    assert_eq!(hits.text, "JS     é: new\r\n");
    assert_eq!(inserted("p", "a\nb\n", "a\nx\nb\n").unwrap(), ["x"]);
    assert!(inserted("p", "", "x\n".repeat(1001).as_str()).is_err());
}
