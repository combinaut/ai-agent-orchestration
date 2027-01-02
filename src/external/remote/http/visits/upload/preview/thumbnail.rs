use super::{Exec, Instant, Redirection, Source, Transfer, fs, io, run};
use crate::external::remote::log::cards::SMALL;

const LONG: f64 = 768.0;

impl Source {
    fn thumbnail(&self, short: f64, quality: &str) -> Exec {
        let scale = (short / self.width.min(self.height)).min(1.0);
        let width = (self.width * scale).round();
        let height = (self.height * scale).round();
        let mut job = Exec::cmd("/usr/bin/sips");
        if scale < 1.0 {
            job = job.args(["-z", &height.to_string(), &width.to_string()]);
        }
        if width.max(height) > LONG {
            job = job.args([
                "-c",
                &height.min(LONG).to_string(),
                &width.min(LONG).to_string(),
            ]);
        }
        job.args(["-s", "format", "jpeg", "-s", "formatOptions", quality])
    }
}

pub(super) fn make(
    file: &Transfer,
    source: &Source,
    start: Instant,
    live: &impl Fn() -> bool,
) -> io::Result<Vec<u8>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("small.jpg");
    fit(|short, quality| {
        let job = source
            .thumbnail(short, quality)
            .arg(&file.path)
            .arg("--out")
            .arg(&path)
            .stdout(Redirection::Null);
        if !run(job, start, live)? {
            return Err(io::Error::other("thumbnail unavailable"));
        }
        fs::metadata(&path).map(|meta| meta.len())
    })?;
    fs::read(path)
}

fn fit(mut encode: impl FnMut(f64, &str) -> io::Result<u64>) -> io::Result<()> {
    for (short, quality) in [(352.0, "85"), (352.0, "60"), (352.0, "45"), (324.0, "45")] {
        if (1..=SMALL).contains(&encode(short, quality)?) {
            return Ok(());
        }
    }
    Err(io::Error::other("thumbnail too large"))
}

#[test]
fn thumbnail_reduces_quality_before_dimensions() {
    let mut attempts = Vec::new();
    fit(|short, quality| {
        attempts.push((short, quality.to_owned()));
        Ok(if attempts.len() == 4 {
            192 * 1024
        } else {
            192 * 1024 + 1
        })
    })
    .unwrap();
    assert_eq!(
        attempts,
        [
            (352.0, "85".into()),
            (352.0, "60".into()),
            (352.0, "45".into()),
            (324.0, "45".into())
        ]
    );
    assert!(fit(|_, _| Ok(192 * 1024 + 1)).is_err());
}

#[test]
fn thumbnail_stops_at_the_first_fit_or_failure() {
    for size in [1, 192 * 1024] {
        let mut calls = 0;
        fit(|_, _| {
            calls += 1;
            Ok(size)
        })
        .unwrap();
        assert_eq!(calls, 1);
    }
    let mut calls = 0;
    assert!(
        fit(|_, _| {
            calls += 1;
            Err(io::Error::other("cancelled"))
        })
        .is_err()
    );
    assert_eq!(calls, 1);
}
