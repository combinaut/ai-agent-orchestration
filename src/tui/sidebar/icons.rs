pub(crate) const VENDORS: [&str; 18] = [
    "claude",
    "codex",
    "opencode",
    "omp",
    "cline",
    "mastracode",
    "kimi",
    "kilo",
    "maki",
    "pi",
    "hermes",
    "cursor",
    "copilot",
    "deepseek",
    "gemini",
    "gpt",
    "qwen",
    "agy",
];
pub(crate) fn glyph(vendor: &str) -> Option<char> {
    let i = VENDORS.iter().position(|v| *v == vendor)?;
    char::from_u32(
        0x0010_2000
            + if vendor == "agy" {
                18
            } else {
                u32::try_from(i).ok()?
            },
    )
}
pub(super) fn title(name: &str) -> String {
    let mut start = true;
    name.chars()
        .map(|c| {
            let upper = start;
            start = !c.is_alphabetic();
            if upper {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}
pub(super) fn icon(name: &str, choice: &str) -> String {
    let vendor = name.split('-').next().unwrap_or_default().to_lowercase();
    let family = if vendor == "codex" { "gpt" } else { &vendor };
    match choice {
        "Off" => String::new(),
        "Font" if let Some(c) = glyph(family) => c.to_string(),
        _ => title(&vendor.chars().take(6).collect::<String>()),
    }
}
pub(super) fn stripe(i: usize, worker: bool) -> String {
    format!("{}{}", if worker { "▎" } else { "▆" }, "\u{200b}".repeat(i))
}
