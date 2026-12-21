use regex::{Regex, Replacer};
use std::{borrow::Cow, sync::LazyLock};

pub(super) struct Pattern(LazyLock<Result<Regex, regex::Error>>);
impl Pattern {
    pub(super) fn is_match(&self, text: &str) -> bool {
        self.0.as_ref().is_ok_and(|re| re.is_match(text))
    }
    pub(super) fn replace_all<'a>(
        &self,
        text: &'a str,
        replacement: impl Replacer,
    ) -> Cow<'a, str> {
        self.0
            .as_ref()
            .map_or(Cow::Borrowed(text), |re| re.replace_all(text, replacement))
    }
    pub(super) fn captures_iter<'a>(
        &self,
        text: &'a str,
    ) -> impl Iterator<Item = regex::Captures<'a>> {
        self.0.iter().flat_map(move |re| re.captures_iter(text))
    }
    pub(super) fn split<'a>(&self, text: &'a str) -> impl Iterator<Item = &'a str> {
        self.0.iter().flat_map(move |re| re.split(text))
    }
}
macro_rules! patterns {
    ($($name:ident = $source:literal;)+) => {
        $(pub(super) static $name:Pattern=Pattern(LazyLock::new(||Regex::new($source)));)+
        const ALL:&[&Pattern]=&[$(&$name),+];
    }
}

pub(super) fn validate() -> Result<(), super::GuardError> {
    check(ALL)
}
fn check(patterns: &[&'static Pattern]) -> Result<(), super::GuardError> {
    for pattern in patterns {
        if let Some(Err(error)) = LazyLock::get(&pattern.0) {
            return Err(super::GuardError::Pattern(error));
        }
    }
    Ok(())
}

#[test]
fn all_patterns_compile() {
    for pattern in ALL {
        assert!(pattern.0.is_ok());
    }
    assert!(validate().is_ok());
}

patterns! {
    PROMPT = r"(?i)^\s*/(?:model|models|scoped-models|settings)\b";
    AGY_FLAGS = r"^-+(?:dangerously-skip-permissions|remote-agent|remote-control)(?:=|$)";
    CONFIG_KEY = r"(?i)^(?:sandbox|approval|default_permissions|permissions|profiles|hooks)";
    RESTRICTED = r"^(?:-[sap]|--(?:dangerously-bypass-(?:hook-trust|approvals-and-sandbox)|yolo|full-auto|approve-for-me|ask-for-approval|add-dir|sandbox|profile|disable=hook))";
    ATTRIBUTION = r"(?i)co-authored-by:[^\n]*(?:anthropic\.com|openai\.com|chatgpt\.com)|(?:co-authored-by:|generated-by:)\s*(?:Claude|Codex|ChatGPT|OpenAI|Copilot|Gemini)|Generated (?:with|using) \[?(?:Claude Code|Codex|ChatGPT|OpenAI|Copilot|Gemini)|🤖\s*Generated|claude\.ai/code/session_";
    PUSH_COMMAND = r"\bgit\b[^;&|\n]*\bpush\b[^;&|\n]*\b(?:main|master)\b";
    MESSAGE_COMMAND = r"\b(?:git\s+commit|gh\s+(?:\S+\s+)*(?:pr\s+(?:create|edit|merge)|api))\b";
    PYTHON_CODE = r"^-[bBdEhiIOqsSuvV]*[mc]";
    PYTHON_VALUE = r"^-[bBdEhiIOqsSuvV]*[WX]$";
    PYTHON_FLAGS = r"^-[bBdEhiIOqsSuvV]*(?:[WX].*)?$";
    RESOURCE = r"^/?repos/[^/]+/[^/]+/(?:pulls(?:/\d+)?|issues/\d+)/?(?:\?[^#]*)?$";
    COMMENT = r"/(?:comments|reviews)\b";
    SHALLOW = r"^--(?:unshallow$|depth|deepen|shallow-)";
    RECURSIVE = r"^-[A-Za-z]*r";
    TREE_INPUT = r"<\s*<\s*\(\s*git\s+(?:rev-list\s+[^)]*--objects|ls-files|ls-tree\s+[^)]*(?:-[A-Za-z]*r|--recursive))";
    WIKI = r"\.wiki(?:\.git)?/*$";
    CONTINUATION = r"\\\n[ \t]*";
    VITE = r"(?i)vit\W";
    PROTECTED = r"(?i)vite|puma|rails|bin/dev|dev-instance|node|ruby|bundle|sidekiq|esbuild|foreman|overmind";
    VARIABLE = r"\$\{?(\w+)";
    HEREDOC = r#"<<-?[ \t]*['"]?(\w+)"#;
    ECHO_FLAGS = r"^-[neE]*$";
    ESCAPE = r"(?s)\\(0[0-7]{0,3}|[1-7][0-7]{0,2}|x[\da-fA-F]{1,2}|u[\da-fA-F]{1,4}|U[\da-fA-F]{1,8}|.)";
    FORMAT = r"%(\d+\$)?([-+ #0']*)([1-9]\d*|\*)?(\.\*|\.\d*)?[hlLjtz]*([a-zA-Z%])";
    EXPANSION = r"\$\{?(\w+)\}?";
    APPEND = r"^(?:-[a-z]*a[a-z]*|--append)$";
    ASSIGNMENT = r"^[A-Za-z_]\w*=";
    INVALID_LOOKUP = r"command\s+-[pVv]+\s+-[^pvV-]|/dev/null[^\s;&|]|>&[12][^\s;&|]|&>>?\s*/dev/null[ \t]+[^\s;&|]";
    QUIET_REDIRECT = r"&?>>?[ \t]*/dev/null|>&[12]";
    LOOKUP = r"^(?:(?:if|elif|then|else|!)(?:[ \t]+|$))*(?:fi|(?:command(?:[ \t]+-p+)*[ \t]+-p*[vV][pvV]*|echo|true|false|exit)(?:[ \t]+[A-Za-z0-9_.+/:,%@-]+)*)?$";
    SEPARATOR = r"\n|;|&&|\|\|";
}

#[test]
fn invalid_rule_denies() {
    static INVALID: Pattern = Pattern(LazyLock::new(|| Err(regex::Error::CompiledTooBig(0))));
    assert!(!INVALID.is_match("x"));
    let error = check(&[&INVALID]).unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert!(error.to_string().contains("Cannot compile guard pattern"));
}
