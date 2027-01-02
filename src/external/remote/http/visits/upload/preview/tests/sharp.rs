use super::*;

fn picture(width: u32, height: u32) -> (u32, u32) {
    let (home, mut file) = fixture();
    file.path.set_extension("jpg");
    let result = std::process::Command::new("/usr/bin/sips")
        .args([
            "-z",
            &height.to_string(),
            &width.to_string(),
            "-s",
            "format",
            "jpeg",
            "web/remote/public/h180.png",
            "--out",
        ])
        .arg(&file.path)
        .output()
        .unwrap();
    assert!(result.status.success());
    let bytes = render(&file, || true).unwrap();
    assert!(bytes.starts_with(&[255, 216, 255]) && bytes.len() <= 192 * 1024);
    let small = home.path().join("small.jpg");
    fs::write(&small, bytes).unwrap();
    dimensions(&small)
}

fn dimensions(path: &std::path::Path) -> (u32, u32) {
    let info = std::process::Command::new("/usr/bin/sips")
        .args(["-g", "pixelWidth", "-g", "pixelHeight"])
        .arg(path)
        .output()
        .unwrap();
    let text = String::from_utf8(info.stdout).unwrap();
    let value = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key))
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    };
    (value("pixelWidth:"), value("pixelHeight:"))
}

#[test]
fn phone_thumbnail_shapes() {
    for (w, h, expected) in [
        (590, 1280, (352, 764)),
        (1280, 590, (764, 352)),
        (800, 800, (352, 352)),
        (120, 180, (120, 180)),
        (324, 700, (324, 700)),
        (500, 8000, (352, 768)),
        (8000, 500, (768, 352)),
        (200, 3200, (200, 768)),
    ] {
        assert_eq!(picture(w, h), expected, "{w} x {h}");
    }
}
