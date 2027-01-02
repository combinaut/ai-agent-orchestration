use super::*;
#[test]
fn sent_pixels_and_bytes() {
    for (format, max) in [
        ("png", 24_000_000),
        ("jpeg", 50_000_000),
        ("heic", 50_000_000),
    ] {
        pixels(format, max);
    }
    for (view, limit, side) in [(View::Small, 192 * 1024, 704), (View::Large, 2 * MIB, 1600)] {
        sizes(view, limit, side);
    }
}

fn pixels(format: &str, max: u32) {
    for pixels in [max, max + 1, 2 * max] {
        let info = format!("format: {format}\npixelWidth: {pixels}\npixelHeight: 1");
        assert_eq!(dimensions(&info, View::Small).is_some(), pixels == max);
    }
}

fn sizes(view: View, limit: u64, side: u32) {
    for n in [limit, limit + 1, 2 * limit] {
        assert_eq!(view.fits(n), n == limit);
    }
    for n in [side, side + 1, side * 2] {
        assert_eq!(view.resize(f64::from(n)), n > side);
    }
}

#[test]
fn sent_format_requires_a_supported_probe() {
    for (format, ok) in [
        ("png", true),
        ("gif", true),
        ("webp", true),
        ("pdf", true),
        ("heif", true),
        ("svg", false),
        ("html", false),
        ("unknown", false),
    ] {
        let info = format!("format: {format}\npixelWidth: 32\npixelHeight: 32");
        assert_eq!(dimensions(&info, View::Small).is_some(), ok, "{format}");
    }
}
