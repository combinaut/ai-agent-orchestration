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
    let key = match vendor {
        "codex" => "gpt",
        "agy" => "gemini",
        other => other,
    };
    let i = VENDORS.iter().position(|v| *v == key)?;
    char::from_u32(0x0010_2000 + u32::try_from(i).ok()?)
}

pub(crate) fn provider_glyph(p: crate::Provider) -> char {
    let key = match p {
        crate::Provider::Claude => "claude",
        crate::Provider::Codex => "codex",
        crate::Provider::Gemini => "gemini",
    };
    glyph(key).unwrap_or('?')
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
pub(crate) fn icon(name: &str, choice: &str) -> String {
    let vendor = name.split('-').next().unwrap_or_default().to_lowercase();
    match choice {
        "Off" => String::new(),
        "Font" if let Some(c) = glyph(&vendor) => c.to_string(),
        _ => title(&vendor.chars().take(6).collect::<String>()),
    }
}
pub(super) fn stripe(i: usize, worker: bool) -> String {
    format!("{}{}", if worker { "▎" } else { "▆" }, "\u{200b}".repeat(i))
}

#[cfg(test)]
#[test]
fn sidebar_and_status_line_glyphs_match() {
    let status = crate::domain::usage::sample_line(false, true);
    let rows: Vec<String> = [
        (crate::Provider::Claude, "claude"),
        (crate::Provider::Codex, "codex"),
        (crate::Provider::Codex, "gpt"),
        (crate::Provider::Gemini, "gemini"),
        (crate::Provider::Gemini, "agy"),
    ]
    .into_iter()
    .map(|(provider, vendor)| {
        let side = icon(vendor, "Font");
        let bar = provider_glyph(provider).to_string();
        assert_eq!(side, bar, "mismatch for {vendor}");
        assert!(status.contains(&bar), "missing {bar} in {status}");
        format!("{vendor:<8} U+{:06X}", side.chars().next().unwrap() as u32)
    })
    .collect();
    insta::assert_snapshot!("VendorGlyphs", rows.join("\n"));
}
