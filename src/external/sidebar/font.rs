use super::{Duration, Instant, Path, env};
use crate::{
    external::usage,
    tui::sidebar::icons::{VENDORS, glyph},
};
use std::process::Command;
#[derive(Default)]
pub(super) struct Font {
    checks: u8,
    retry: f64,
    choice: Option<&'static str>,
}
fn local() -> Command {
    if cfg!(target_os = "macos") {
        let mut c = Command::new("/usr/bin/osascript");
        c.args([
            "-l",
            "JavaScript",
            "-e",
            r#"ObjC.import("CoreText")
const base = $.CTFontCreateWithName($("Menlo"),13,null)
const font = $.CTFontCreateForString(base,$("\u{102000}"),$.CFRangeMake(0,2))
ObjC.unwrap(ObjC.castRefToObject($.CTFontCopyFamilyName(font)))"#,
        ]);
        c
    } else {
        let mut c = Command::new("fc-match");
        c.args(["-f", "%{family}", "monospace:charset=102000-102010 102012"]);
        c
    }
}
fn ghostty_command() -> Command {
    let mut command = Command::new("ghostty");
    let sample = VENDORS.into_iter().filter_map(glyph).collect::<String>();
    command.args(["+show-face", &format!("--string={sample}")]);
    command
}
fn probe() -> Option<bool> {
    if env::var_os("SSH_CONNECTION").is_some_and(|s| !s.is_empty()) {
        return Some(false);
    }
    let ghostty = env::var("TERM_PROGRAM").is_ok_and(|s| s.eq_ignore_ascii_case("ghostty"))
        || env::var_os("GHOSTTY_RESOURCES_DIR").is_some();
    let end = Instant::now() + Duration::from_secs(1);
    let mut command = if ghostty { ghostty_command() } else { local() };
    let result = usage::output(&mut command, end).or_else(|| {
        let app = Path::new("/Applications/Ghostty.app/Contents/MacOS/ghostty");
        if !ghostty || !app.is_file() {
            return None;
        }
        usage::output(Command::new(app).args(command.get_args()), end)
    });
    if result.is_none() && Instant::now() >= end {
        return None;
    }
    let count = if ghostty { VENDORS.len() } else { 1 };
    Some(
        result
            .unwrap_or_default()
            .matches("Herdr Sidebar Icons")
            .count()
            == count,
    )
}
impl Font {
    pub(super) fn detect(&mut self, now: f64, home: &Path) -> &'static str {
        if now < self.retry {
            return self.choice.unwrap_or("Text");
        }
        let Some(found) = probe() else {
            self.retry = now + 60.;
            return "Text";
        };
        self.checks += 1;
        let dir = if cfg!(target_os = "macos") {
            "Library/Fonts"
        } else {
            ".local/share/fonts"
        };
        let settle = !found
            && self.checks < 12
            && home
                .join(dir)
                .join("HerdrSidebarIcons-Regular.ttf")
                .is_file();
        self.retry = if settle { now + 5. } else { f64::INFINITY };
        self.choice = Some(if found { "Font" } else { "Text" });
        self.choice.unwrap_or("Text")
    }
}
