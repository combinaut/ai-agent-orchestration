mod thumbnail;
use super::{Duration, Transfer};
use crate::domain::remote::chat::sent::LARGE;
use crate::external::remote::log::cards::SMALL;
use std::path::Path;
use std::{
    fs,
    io::{self, Read, Seek},
    os::unix::fs::PermissionsExt,
    sync::Mutex,
    time::Instant,
};
use subprocess::{Exec, Redirection};

static CONVERTER: Mutex<()> = Mutex::new(());

pub(super) fn make(file: &Transfer, live: impl Fn() -> bool) -> Option<Vec<u8>> {
    let _permit = CONVERTER.try_lock().ok()?;
    render(file, live)
}

fn render(file: &Transfer, live: impl Fn() -> bool) -> Option<Vec<u8>> {
    let start = Instant::now();
    let jpeg = file.jpeg();
    if let Ok(Some(source)) = convert(&file.path, &jpeg, View::Upload, start, &live)
        && jpeg.metadata().is_ok_and(|m| valid_size(m.len()))
        && fs::set_permissions(&jpeg, fs::Permissions::from_mode(0o600)).is_ok()
        && let Ok(bytes) = thumbnail::make(file, &source, start, &live)
    {
        return Some(bytes);
    }
    let _ = fs::remove_file(jpeg);
    None
}

pub(in crate::external::remote::http::visits) struct Source {
    width: f64,
    height: f64,
    pdf: bool,
}

const PHOTO: f64 = 50_000_000.0;
const SCREEN: f64 = 24_000_000.0;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::external::remote::http::visits) enum View {
    Upload,
    Small,
    Large,
}

impl View {
    fn side(self) -> u32 {
        if self == Self::Small { 704 } else { 1600 }
    }
    fn resize(self, side: f64) -> bool {
        side > f64::from(self.side())
    }
    fn fits(self, size: u64) -> bool {
        if self == Self::Small {
            (1..=SMALL).contains(&size)
        } else {
            valid_size(size)
        }
    }
}

pub(in crate::external::remote::http::visits) fn convert(
    input: &Path,
    output: &Path,
    view: View,
    start: Instant,
    live: &impl Fn() -> bool,
) -> io::Result<Option<Source>> {
    let Some(source) = probe(input, view, start, live)? else {
        return Ok(None);
    };
    let qualities: &[&str] = if view == View::Upload {
        &[""]
    } else {
        &["85", "60", "45"]
    };
    for quality in qualities {
        let mut job = Exec::cmd("/usr/bin/sips").args(["-s", "format", "jpeg"]);
        if !quality.is_empty() {
            job = job.args(["-s", "formatOptions", *quality]);
        }
        if source.pdf || view.resize(source.width.max(source.height)) {
            job = job.args(["-Z", &view.side().to_string()]);
        }
        let job = job
            .arg(input)
            .arg("--out")
            .arg(output)
            .stdout(Redirection::Null);
        if !run(job, start, live)? {
            return Ok(None);
        }
        if view.fits(output.metadata()?.len()) {
            return Ok(Some(source));
        }
    }
    Ok(None)
}

fn probe(
    input: &Path,
    view: View,
    start: Instant,
    live: &impl Fn() -> bool,
) -> io::Result<Option<Source>> {
    let mut info = tempfile::tempfile()?;
    let probe = Exec::cmd("/usr/bin/sips")
        .args(["-g", "format", "-g", "pixelWidth", "-g", "pixelHeight"])
        .arg(input)
        .stdout(info.try_clone()?);
    if !run(probe, start, live)? {
        return Ok(None);
    }
    info.rewind()?;
    let mut output = String::new();
    info.take(8192).read_to_string(&mut output)?;
    Ok(dimensions(&output, view))
}

fn dimensions(output: &str, view: View) -> Option<Source> {
    let format = output
        .lines()
        .find_map(|l| l.trim().strip_prefix("format:"))?
        .trim();
    if !crate::domain::remote::message::previewable(format) {
        return None;
    }
    let limit = match format {
        "jpeg" | "heic" | "heif" => PHOTO,
        _ if view != View::Upload => SCREEN,
        _ => 16_000_000.0,
    };
    let value = |field: &str| {
        let number = output
            .lines()
            .find_map(|line| line.trim().strip_prefix(field))?
            .trim()
            .parse::<f64>()
            .ok()?;
        if !(0.0..=limit).contains(&number) {
            return None;
        }
        Some(number.ceil())
    };
    let width = value("pixelWidth:")?;
    let height = value("pixelHeight:")?;
    (1.0..=limit).contains(&(width * height)).then_some(Source {
        width,
        height,
        pdf: format == "pdf",
    })
}

fn run(job: Exec, start: Instant, live: &impl Fn() -> bool) -> io::Result<bool> {
    if !in_time(start.elapsed()) || !live() {
        return Ok(false);
    }
    let job = job
        .stdin(Redirection::Null)
        .stderr(Redirection::Null)
        .start()?;
    while in_time(start.elapsed()) && live() {
        match job.wait_timeout(Duration::from_millis(100)) {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) => (),
            Err(_) => break,
        }
    }
    let _ = job.kill();
    let _ = job.wait();
    Ok(false)
}

fn in_time(elapsed: Duration) -> bool {
    elapsed < Duration::from_secs(15)
}
fn valid_size(bytes: u64) -> bool {
    (1..=LARGE).contains(&bytes)
}

#[cfg(test)]
mod tests;
