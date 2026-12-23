use ratatui::style::Color;
use std::{env, fs, path::PathBuf, sync::LazyLock};
use toml::{Table, Value};

pub(super) fn accent() -> Option<Color> {
    static ACCENT: LazyLock<Option<Color>> = LazyLock::new(|| {
        if cfg!(test) || env::var_os("HERDR_SOCKET_PATH").is_none() {
            return None;
        }
        let config = config_path()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| toml::from_str(&text).ok());
        Some(configured(config.as_ref(), terminal_mode()))
    });
    *ACCENT
}

fn config_path() -> Option<PathBuf> {
    if let Some(path) = env::var_os("HERDR_CONFIG_PATH") {
        return Some(path.into());
    }
    let root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            crate::external::paths::Paths::from_env()
                .ok()
                .map(|paths| paths.claude.home().join(".config"))
        })?;
    Some(root.join("herdr/config.toml"))
}

fn terminal_mode() -> Option<&'static str> {
    let colors = env::var("COLORFGBG").ok()?;
    let bg = colors.rsplit(';').next()?.parse::<u8>().ok()?;
    match bg {
        0..=6 | 8 => Some("dark"),
        7 | 9..=15 => Some("light"),
        _ => None,
    }
}

fn configured(config: Option<&Table>, mode: Option<&str>) -> Color {
    let theme = config.and_then(|c| c.get("theme"));
    let custom = theme.and_then(|t| t.get("custom"));
    let override_color =
        |table: Option<&Value>| table?.get("accent")?.as_str().and_then(parse_color);
    let auto = theme
        .and_then(|t| t.get("auto_switch"))
        .and_then(Value::as_bool)
        == Some(true);
    let mode = mode.filter(|_| auto);
    override_color(mode.and_then(|mode| custom?.get(mode)))
        .or_else(|| override_color(custom))
        .or_else(|| override_color(config.and_then(|c| c.get("ui"))))
        .unwrap_or_else(|| built_in(theme_name(theme, mode)))
}

fn theme_name<'a>(theme: Option<&'a Value>, mode: Option<&str>) -> &'a str {
    let get = |key| theme?.get(key)?.as_str();
    match mode {
        Some("light") => get("light_name").unwrap_or("catppuccin-latte"),
        Some("dark") => get("dark_name").unwrap_or("catppuccin"),
        _ => get("name").unwrap_or("catppuccin"),
    }
}

fn parse_color(text: &str) -> Option<Color> {
    if let Some(parameters) = text.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let values = parameters
            .split(',')
            .map(|number| number.trim().parse::<u8>())
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        let [r, g, b] = *values.as_slice() else {
            return None;
        };
        return Some(Color::Rgb(r, g, b));
    }
    if let Some(hex) = text
        .strip_prefix('#')
        .filter(|hex| hex.len() == 3 && hex.is_ascii())
    {
        let expanded = hex.chars().flat_map(|ch| [ch; 2]).collect::<String>();
        return format!("#{expanded}").parse().ok();
    }
    text.parse().ok()
}

fn built_in(name: &str) -> Color {
    match name.to_lowercase().replace([' ', '_'], "-").as_str() {
        "terminal" => Color::Blue,
        "catppuccin-latte" | "latte" | "light" => Color::Rgb(30, 102, 245),
        "tokyo-night" | "tokyonight" => Color::Rgb(122, 162, 247),
        "tokyo-night-day" | "tokyo-day" | "tokyonight-day" => Color::Rgb(46, 125, 233),
        "dracula" => Color::Rgb(189, 147, 249),
        "nord" => Color::Rgb(136, 192, 208),
        "gruvbox" | "gruvbox-dark" => Color::Rgb(215, 153, 33),
        "gruvbox-light" => Color::Rgb(7, 102, 120),
        "one-dark" | "onedark" => Color::Rgb(97, 175, 239),
        "one-light" | "onelight" => Color::Rgb(64, 120, 242),
        "solarized" | "solarized-dark" | "solarized-light" => Color::Rgb(38, 139, 210),
        "kanagawa" => Color::Rgb(126, 156, 216),
        "kanagawa-lotus" | "lotus" => Color::Rgb(77, 105, 155),
        "rose-pine" | "rosepine" => Color::Rgb(196, 167, 231),
        "rose-pine-dawn" | "rosepine-dawn" | "dawn" => Color::Rgb(144, 122, 169),
        "vesper" => Color::Rgb(255, 199, 153),
        _ => Color::Rgb(137, 180, 250),
    }
}

#[test]
fn theme_accent_uses_current_mode_and_overrides() {
    let config = toml::from_str(
        r#"
        [theme]
        name = "gruvbox"
        auto_switch = true
        light_name = "gruvbox-light"
        [theme.custom.dark]
        accent = "rgb(180, 21, 35)"
    "#,
    )
    .unwrap();
    assert_eq!(configured(Some(&config), None), Color::Rgb(215, 153, 33));
    assert_eq!(
        configured(Some(&config), Some("light")),
        Color::Rgb(7, 102, 120)
    );
    assert_eq!(
        configured(Some(&config), Some("dark")),
        Color::Rgb(180, 21, 35)
    );
}
