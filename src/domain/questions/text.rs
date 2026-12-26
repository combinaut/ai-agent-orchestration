use std::collections::BTreeMap;

pub(crate) struct Question {
    pub(crate) plain: String,
    pub(crate) markdown: String,
    options: Option<BTreeMap<char, String>>,
}
impl Question {
    pub(crate) fn parse(raw: &str) -> Self {
        let plain: String = raw
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect();
        let mut options = None;
        let mut active = false;
        let mut lines = Vec::new();
        for line in plain.lines() {
            if options.is_none() && line.trim() == "## Options" {
                options = Some(BTreeMap::new());
                active = true;
            } else if line.trim_start().starts_with('#') {
                active = false;
            }
            if active
                && let Some((digit, label)) = option(line)
                && let Some(map) = options.as_mut()
            {
                map.insert(digit, normalize_spaces(label));
                lines.push(format!("{digit}\\. {label}  "));
                continue;
            }
            lines.push(line.to_owned());
        }
        let hide = |text: &str| text.replace("Answer in the Coordinator pane.", "");
        Self {
            plain: hide(plain.trim_end()),
            markdown: hide(&lines.join("\n")),
            options,
        }
    }
    pub(crate) fn has_options(&self) -> bool {
        self.options.as_ref().is_some_and(|map| !map.is_empty())
    }
    pub(crate) fn option_label(&self, id: char) -> Option<&str> {
        self.options.as_ref()?.get(&id).map(String::as_str)
    }
    pub(crate) fn click(&self, line: &str) -> Option<char> {
        let (digit, label) = option(line.trim_start())?;
        let original = self.option_label(digit)?;
        let shown = normalize_spaces(label);
        (original.starts_with(&shown) && !shown.is_empty()).then_some(digit)
    }
    pub(crate) fn answer(&self, id: char) -> Option<String> {
        match &self.options {
            Some(map) => map.get(&id).map(|label| format!("{id} \"{label}\"")),
            None => Some(id.to_string()),
        }
    }
}
pub(crate) fn normalize_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn option(line: &str) -> Option<(char, &str)> {
    let mut chars = line.chars();
    let digit = chars.next().filter(|d| matches!(d, '1'..='9'))?;
    Some((digit, chars.as_str().strip_prefix(". ")?))
}

#[test]
fn ids_and_controls() {
    let q = Question::parse(
        "1. intro\n## Options\n1. old\n1.  a\t \"b\"\u{7f}\u{1b}\n3. \n # Stop\n2. no",
    );
    assert_eq!(q.answer('1').as_deref(), Some("1 \"a \"b\"\""));
    assert_eq!(q.answer('2'), None);
    assert_eq!(q.answer('3').as_deref(), Some("3 \"\""));
    assert!(
        q.markdown
            .starts_with("1. intro\n## Options\n1\\. old  \n1\\.")
    );
    assert!(q.markdown.ends_with("2. no"));
    assert_eq!(Question::parse("why").answer('9').as_deref(), Some("9"));
}
