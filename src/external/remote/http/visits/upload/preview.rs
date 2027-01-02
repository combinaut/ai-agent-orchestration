mod thumbnail;
use super::{Duration, MIB, Transfer};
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
    if let Ok(Some(source)) = convert(file, start, &live)
        && jpeg.metadata().is_ok_and(|m| valid_size(m.len()))
        && fs::set_permissions(&jpeg, fs::Permissions::from_mode(0o600)).is_ok()
        && let Ok(bytes) = thumbnail::make(file, &source, start, &live)
    {
        return Some(bytes);
    }
    let _ = fs::remove_file(jpeg);
    None
}

struct Source {
    width: f64,
    height: f64,
    pdf: bool,
}

fn convert(
    file: &Transfer,
    start: Instant,
    live: &impl Fn() -> bool,
) -> io::Result<Option<Source>> {
    let mut info = tempfile::tempfile()?;
    let probe = Exec::cmd("/usr/bin/sips")
        .args(["-g", "format", "-g", "pixelWidth", "-g", "pixelHeight"])
        .arg(&file.path)
        .stdout(info.try_clone()?);
    if !run(probe, start, live)? {
        return Ok(None);
    }
    info.rewind()?;
    let mut output = String::new();
    info.take(8192).read_to_string(&mut output)?;
    let Some(source) = dimensions(&output) else {
        return Ok(None);
    };
    let mut job = Exec::cmd("/usr/bin/sips").args(["-s", "format", "jpeg"]);
    if source.pdf || source.width.max(source.height) > 1600.0 {
        job = job.args(["-Z", "1600"]);
    }
    let converted = run(
        job.arg(&file.path)
            .arg("--out")
            .arg(file.jpeg())
            .stdout(Redirection::Null),
        start,
        live,
    )?;
    Ok(converted.then_some(source))
}

fn dimensions(output: &str) -> Option<Source> {
    let format = output
        .lines()
        .find_map(|l| l.trim().strip_prefix("format:"))?
        .trim();
    if !crate::domain::remote::message::previewable(format) {
        return None;
    }
    let limit = match format {
        "jpeg" | "heic" | "heif" => 50_000_000.0,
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
    (1..=2 * MIB).contains(&bytes)
}

#[cfg(test)]
mod tests;
