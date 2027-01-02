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
    let start = Instant::now();
    let jpeg = file.jpeg();
    if convert(file, start, &live).is_ok_and(|ok| ok)
        && jpeg.metadata().is_ok_and(|m| valid_size(m.len()))
        && fs::set_permissions(&jpeg, fs::Permissions::from_mode(0o600)).is_ok()
        && let Ok(bytes) = thumbnail(file, start, &live)
    {
        return Some(bytes);
    }
    let _ = fs::remove_file(jpeg);
    None
}

fn convert(file: &Transfer, start: Instant, live: &impl Fn() -> bool) -> io::Result<bool> {
    let mut info = tempfile::tempfile()?;
    let probe = Exec::cmd("/usr/bin/sips")
        .args(["-g", "format", "-g", "pixelWidth", "-g", "pixelHeight"])
        .arg(&file.path)
        .stdout(info.try_clone()?);
    if !run(probe, start, live)? {
        return Ok(false);
    }
    info.rewind()?;
    let mut output = String::new();
    info.take(8192).read_to_string(&mut output)?;
    let Some(resize) = resize_to_fit(&output) else {
        return Ok(false);
    };
    let mut job = Exec::cmd("/usr/bin/sips").args(["-s", "format", "jpeg"]);
    if resize {
        job = job.args(["-Z", "1600"]);
    }
    run(
        job.arg(&file.path)
            .arg("--out")
            .arg(file.jpeg())
            .stdout(Redirection::Null),
        start,
        live,
    )
}

fn resize_to_fit(output: &str) -> Option<bool> {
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
    (1.0..=limit)
        .contains(&(width * height))
        .then_some(format == "pdf" || width.max(height) > 1600.0)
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

fn thumbnail(file: &Transfer, start: Instant, live: &impl Fn() -> bool) -> io::Result<Vec<u8>> {
    use crate::external::remote::log::cards::SMALL;
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("small.jpg");
    let job = Exec::cmd("/usr/bin/sips")
        .args([
            "-Z",
            "256",
            "-s",
            "format",
            "jpeg",
            "-s",
            "formatOptions",
            "65",
        ])
        .arg(file.jpeg())
        .arg("--out")
        .arg(&path)
        .stdout(Redirection::Null);
    if !run(job, start, live)? || fs::metadata(&path)?.len() > SMALL {
        return Err(io::Error::other("thumbnail unavailable"));
    }
    fs::read(path)
}

#[cfg(test)]
mod tests;
