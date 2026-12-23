pub(crate) fn claude_trust(frame: &str) -> bool {
    headings(frame).any(|line| line.starts_with("Trust this folder?"))
}

pub(crate) fn headings(frame: &str) -> impl Iterator<Item = &str> {
    frame
        .lines()
        .map(|line| line.trim_start_matches(|c: char| c.is_whitespace() || "│┃║".contains(c)))
}
