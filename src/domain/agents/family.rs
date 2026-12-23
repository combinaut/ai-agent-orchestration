pub(crate) const FAMILIES: [(&str, &str); 3] = [
    ("claude", "#d97757"),
    ("gemini", "#4285f4"),
    ("pi", "#ac84db"),
];

pub(crate) fn shade(name: &str) -> Option<&'static str> {
    let family = if name == "agy" { "gemini" } else { name };
    FAMILIES
        .iter()
        .find(|(key, _)| *key == family)
        .map(|(_, hex)| *hex)
}

pub(crate) fn paint(name: &str, text: &str) -> String {
    let Some(rgb) = shade(name).and_then(|hex| u32::from_str_radix(&hex[1..], 16).ok()) else {
        return text.into();
    };
    let (r, g, b) = (rgb >> 16, (rgb >> 8) & 255, rgb & 255);
    format!("\x1b[38;2;{r};{g};{b}m{text}\x1b[0m")
}
