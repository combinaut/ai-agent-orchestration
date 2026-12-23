use super::herdr;
use ratatui::{
    Frame,
    buffer::Cell,
    style::{Color, Modifier},
};
use std::{env, sync::LazyLock};

pub(in crate::tui) fn paint_popup(frame: &mut Frame) {
    static PANEL: LazyLock<Option<Surface>> = LazyLock::new(|| {
        // Herdr omits the pane ID from popup processes.
        if env::var("HERDR_ENV").as_deref() != Ok("1") || env::var_os("HERDR_PANE_ID").is_some() {
            return None;
        }
        herdr::palette()?.panel_bg.map(Surface::new)
    });
    if let Some(surface) = &*PANEL {
        for cell in &mut frame.buffer_mut().content {
            surface.paint(cell);
        }
    }
}

struct Surface {
    bg: Color,
    brightness: f64,
    ink: Color,
    muted: Color,
}

impl Surface {
    fn new(bg: Color) -> Self {
        let brightness = luminance(bg).unwrap_or_default();
        let ink = ink(brightness);
        let muted = if ink == Color::Black {
            Color::Rgb(64, 64, 64)
        } else {
            Color::Rgb(208, 208, 208)
        };
        let muted = readable(muted, brightness).unwrap_or(ink);
        Self {
            bg,
            brightness,
            ink,
            muted,
        }
    }

    fn paint(&self, cell: &mut Cell) {
        let brightness = if cell.bg == Color::Reset {
            cell.bg = self.bg;
            self.brightness
        } else {
            luminance(cell.bg).unwrap_or(self.brightness)
        };
        let dim = cell.modifier.contains(Modifier::DIM);
        if dim {
            cell.modifier.remove(Modifier::DIM);
        }
        if cell.fg == Color::Reset || dim && cell.fg == Color::DarkGray {
            cell.fg = if dim { self.muted } else { self.ink };
        } else if cell.symbol() != " " && readable(cell.fg, brightness).is_none() {
            match cell.symbol() {
                "▆" | "▎" => cell.bg = ink(luminance(cell.fg).unwrap_or_default()),
                _ => cell.fg = contrasting_color(cell.fg, brightness),
            }
        }
    }
}

fn readable(fg: Color, bg: f64) -> Option<Color> {
    let fg_luminance = luminance(fg)?;
    let contrast = (fg_luminance.max(bg) + 0.05) / (fg_luminance.min(bg) + 0.05);
    (contrast >= 4.5).then_some(fg)
}

fn contrasting_color(fg: Color, background: f64) -> Color {
    let target = ink(background);
    let Some((r, g, b)) = rgb(fg) else {
        return target;
    };
    let endpoint = if target == Color::White { 255 } else { 0 };
    [1, 2, 3]
        .into_iter()
        .find_map(|amount| {
            let mix = |value| ((u16::from(value) * (4 - amount) + endpoint * amount) / 4) as u8;
            readable(Color::Rgb(mix(r), mix(g), mix(b)), background)
        })
        .unwrap_or(target)
}

fn ink(background: f64) -> Color {
    if background > 0.179 {
        Color::Black
    } else {
        Color::White
    }
}

fn luminance(color: Color) -> Option<f64> {
    let (r, g, b) = rgb(color)?;
    let linear = |value| {
        let value = f64::from(value) / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    Some(0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b))
}

fn rgb(color: Color) -> Option<(u8, u8, u8)> {
    Some(match color {
        Color::Reset => return None,
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Black => (0, 0, 0),
        Color::Red => (128, 0, 0),
        Color::Green => (0, 128, 0),
        Color::Yellow => (128, 128, 0),
        Color::Blue => (0, 0, 128),
        Color::Magenta => (128, 0, 128),
        Color::Cyan => (0, 128, 128),
        Color::Gray => (192, 192, 192),
        Color::DarkGray => (128, 128, 128),
        Color::LightRed => (255, 0, 0),
        Color::LightGreen => (0, 255, 0),
        Color::LightYellow => (255, 255, 0),
        Color::LightBlue => (0, 0, 255),
        Color::LightMagenta => (255, 0, 255),
        Color::LightCyan => (0, 255, 255),
        Color::White => (255, 255, 255),
        Color::Indexed(index) => indexed_rgb(index),
    })
}

fn indexed_rgb(index: u8) -> (u8, u8, u8) {
    use Color::*;
    const ANSI: [Color; 16] = [
        Black,
        Red,
        Green,
        Yellow,
        Blue,
        Magenta,
        Cyan,
        Gray,
        DarkGray,
        LightRed,
        LightGreen,
        LightYellow,
        LightBlue,
        LightMagenta,
        LightCyan,
        White,
    ];
    match index {
        0..=15 => rgb(ANSI[usize::from(index)]).unwrap_or_default(),
        16..=231 => {
            let index = index - 16;
            let level = [0, 95, 135, 175, 215, 255];
            let channel = |i: u8| level[usize::from(i % 6)];
            (channel(index / 36), channel(index / 6), channel(index))
        }
        _ => {
            let gray = 8 + (index - 232) * 10;
            (gray, gray, gray)
        }
    }
}

#[test]
fn light_and_dark_surfaces_keep_text_and_swatch_contrast() {
    for bg in [Color::Rgb(24, 24, 37), Color::Rgb(239, 241, 245)] {
        let surface = Surface::new(bg);
        let mut hint = Cell::default();
        hint.set_symbol("h")
            .set_style(ratatui::style::Style::new().add_modifier(Modifier::DIM));
        surface.paint(&mut hint);
        assert_eq!(hint.bg, bg);
        assert!(readable(hint.fg, surface.brightness).is_some());
        assert!(!hint.modifier.contains(Modifier::DIM));

        let mut swatch = Cell::default();
        swatch.set_symbol("▆").set_fg(bg);
        surface.paint(&mut swatch);
        assert_eq!(swatch.fg, bg);
        assert!(readable(swatch.fg, luminance(swatch.bg).unwrap()).is_some());

        let mut selection = Cell::default();
        selection.set_symbol("r").set_bg(bg).set_fg(bg);
        surface.paint(&mut selection);
        assert_eq!(selection.bg, bg);
        assert!(readable(selection.fg, surface.brightness).is_some());
    }
}
