use ratatui::style::Color;
use std::{env, fs, path::PathBuf, sync::OnceLock};
use toml::{Table, Value};

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub accent: Color,
    pub panel_bg: Option<Color>,
    pub surface0: Color,
}

static PALETTE: OnceLock<Option<Palette>> = OnceLock::new();
pub(super) fn palette() -> Option<Palette> {
    PALETTE.get().copied().flatten()
}

pub(in crate::tui) fn initialize(input: &mut crate::tui::window::Input) {
    PALETTE.get_or_init(|| {
        if cfg!(test) || env::var_os("HERDR_SOCKET_PATH").is_none() {
            return None;
        }
        let config: Option<Table> = config_path()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| toml::from_str(&text).ok());
        let mode = config
            .as_ref()
            .filter(|c| auto_switch(c.get("theme")))
            .and_then(|_| input.scheme());
        Some(configured(config.as_ref(), mode))
    });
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

fn auto_switch(theme: Option<&Value>) -> bool {
    theme
        .and_then(|t| t.get("auto_switch"))
        .and_then(Value::as_bool)
        == Some(true)
}

fn configured(config: Option<&Table>, mode: Option<&str>) -> Palette {
    let theme = config.and_then(|c| c.get("theme"));
    let custom = theme.and_then(|t| t.get("custom"));
    let auto = auto_switch(theme);
    if auto && mode.is_none() {
        return Palette {
            accent: Color::Reset,
            panel_bg: None,
            surface0: Color::Reset,
        };
    }
    let mode = mode.filter(|_| auto);
    let overrides = |key| {
        mode.and_then(|mode| custom?.get(mode)?.get(key)?.as_str())
            .or_else(|| custom?.get(key)?.as_str())
    };
    let ui_accent = || config?.get("ui")?.get("accent")?.as_str();
    let (accent, panel_bg, surface0) = built_in(theme_name(theme, mode));
    Palette {
        accent: overrides("accent")
            .and_then(parse_color)
            .or_else(|| custom?.get("accent")?.as_str().and_then(parse_color))
            .or_else(|| ui_accent().and_then(parse_color))
            .unwrap_or(accent),
        surface0: overrides("surface0")
            .and_then(parse_color)
            .unwrap_or(surface0),
        panel_bg: match overrides("panel_bg") {
            Some(value) => parse_panel_color(value),
            None => panel_bg,
        },
    }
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
    let text = text.trim().to_ascii_lowercase();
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
    match text.as_str() {
        "purple" => Some(Color::Magenta),
        "grey" => Some(Color::Gray),
        "darkgrey" => Some(Color::DarkGray),
        _ => text.parse().ok(),
    }
}

fn parse_panel_color(text: &str) -> Option<Color> {
    let text = text.trim().to_ascii_lowercase();
    match text.as_str() {
        "black" | "red" | "green" | "yellow" | "blue" | "magenta" | "purple" | "cyan" | "white"
        | "gray" | "grey" | "darkgray" | "darkgrey" | "lightred" | "lightgreen" | "lightyellow"
        | "lightblue" | "lightmagenta" | "lightcyan" => parse_color(&text),
        value if value.starts_with('#') || value.starts_with("rgb(") => parse_color(value),
        _ => None,
    }
}

fn built_in(name: &str) -> (Color, Option<Color>, Color) {
    use Color::Rgb;
    let (accent, panel_bg, surface0) = match name.to_lowercase().replace([' ', '_'], "-").as_str() {
        "catppuccin" | "catppuccin-mocha" => (Rgb(137, 180, 250), Rgb(24, 24, 37), Rgb(49, 50, 68)),
        "catppuccin-latte" | "latte" | "light" => {
            (Rgb(30, 102, 245), Rgb(239, 241, 245), Rgb(204, 208, 218))
        }
        "tokyo-night" | "tokyonight" => (Rgb(122, 162, 247), Rgb(26, 27, 38), Rgb(36, 40, 59)),
        "tokyo-night-day" | "tokyo-day" | "tokyonight-day" => {
            (Rgb(46, 125, 233), Rgb(225, 226, 231), Rgb(196, 200, 218))
        }
        "dracula" => (Rgb(189, 147, 249), Rgb(40, 42, 54), Rgb(68, 71, 90)),
        "nord" => (Rgb(136, 192, 208), Rgb(46, 52, 64), Rgb(59, 66, 82)),
        "gruvbox" | "gruvbox-dark" => (Rgb(215, 153, 33), Rgb(40, 40, 40), Rgb(60, 56, 54)),
        "gruvbox-light" => (Rgb(7, 102, 120), Rgb(251, 241, 199), Rgb(235, 219, 178)),
        "one-dark" | "onedark" => (Rgb(97, 175, 239), Rgb(40, 44, 52), Rgb(44, 49, 58)),
        "one-light" | "onelight" => (Rgb(64, 120, 242), Rgb(250, 250, 250), Rgb(240, 240, 241)),
        "solarized" | "solarized-dark" => (Rgb(38, 139, 210), Rgb(0, 43, 54), Rgb(7, 54, 66)),
        "solarized-light" => (Rgb(38, 139, 210), Rgb(253, 246, 227), Rgb(238, 232, 213)),
        "kanagawa" => (Rgb(126, 156, 216), Rgb(31, 31, 40), Rgb(42, 42, 55)),
        "kanagawa-lotus" | "lotus" => (Rgb(77, 105, 155), Rgb(242, 236, 188), Rgb(220, 213, 172)),
        "rose-pine" | "rosepine" => (Rgb(196, 167, 231), Rgb(25, 23, 36), Rgb(31, 29, 46)),
        "rose-pine-dawn" | "rosepine-dawn" | "dawn" => {
            (Rgb(144, 122, 169), Rgb(250, 244, 237), Rgb(242, 233, 225))
        }
        "vesper" => (Rgb(255, 199, 153), Rgb(26, 26, 26), Rgb(35, 35, 35)),
        "terminal" => return (Color::Blue, None, Color::Reset),
        _ => return (Rgb(137, 180, 250), None, Rgb(49, 50, 68)),
    };
    (accent, Some(panel_bg), surface0)
}

#[cfg(test)]
mod tests;
