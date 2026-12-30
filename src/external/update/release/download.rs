use std::{
    fs::File,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

pub(super) struct Download<'a> {
    stage: &'a Path,
    headers: &'a Path,
    publish: &'a dyn Fn(&str),
    start: Instant,
    total: Option<u64>,
    last: String,
}

impl<'a> Download<'a> {
    pub(super) fn new(stage: &'a Path, headers: &'a Path, publish: &'a dyn Fn(&str)) -> Self {
        Self {
            stage,
            headers,
            publish,
            start: Instant::now(),
            total: None,
            last: String::new(),
        }
    }

    pub(super) fn tick(&mut self) {
        self.sample(self.start.elapsed());
    }

    fn sample(&mut self, elapsed: Duration) {
        if elapsed < Duration::from_secs(3) {
            return;
        }
        let size = self.stage.metadata().map_or(0, |m| m.len());
        if size > 0 && self.total.is_none() {
            self.total = Some(length(self.headers).unwrap_or(0));
        }
        let text = label(size, self.total.unwrap_or(0));
        if self.last != text {
            (self.publish)(&text);
            self.last = text;
        }
    }
}

fn length(path: &Path) -> Option<u64> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(1024 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8_lossy(&bytes);
    content_length(&text)
}

fn content_length(text: &str) -> Option<u64> {
    let response = text
        .rsplit("\r\n\r\n")
        .find(|block| block.starts_with("HTTP/"))?;
    let mut total = None;
    for line in response.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("transfer-encoding") {
            return None;
        }
        if name.eq_ignore_ascii_case("content-length") {
            total = value.trim().parse().ok();
        }
    }
    total
}

fn label(size: u64, total: u64) -> String {
    let mb = size / 1_000_000;
    if total == 0 || total > super::MAX_BINARY || size > total {
        return format!("Downloading orch  {mb} MB");
    }
    let percent = size * 100 / total;
    format!(
        "Downloading orch  {percent}%  ({mb} of {} MB)",
        total / 1_000_000
    )
}

#[test]
fn labels_use_bytes_and_bound_percentages() {
    assert_eq!(
        label(6_300_000, 15_000_000),
        "Downloading orch  42%  (6 of 15 MB)"
    );
    assert_eq!(label(6_300_000, 0), "Downloading orch  6 MB");
    assert_eq!(label(6_300_000, 1), "Downloading orch  6 MB");
}

#[test]
fn only_final_response_supplies_length() {
    let redirect = "HTTP/1.1 302 Found\r\nContent-Length: 12\r\n\r\n";
    let final_header = "HTTP/2 200\r\ncontent-length: 15000000\r\n\r\n";
    assert_eq!(
        content_length(&format!("{redirect}{final_header}")),
        Some(15_000_000)
    );
    assert_eq!(
        content_length(&format!("{redirect}HTTP/2 200\r\n\r\n")),
        None
    );
    assert_eq!(
        content_length(
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n"
        ),
        None
    );
}

#[test]
fn progress_starts_at_three_seconds_and_only_publishes_changes() {
    let stage = tempfile::NamedTempFile::new().unwrap();
    let headers = tempfile::NamedTempFile::new().unwrap();
    stage.as_file().set_len(1_000_000).unwrap();
    let lines = std::cell::RefCell::new(Vec::new());
    let publish = |text: &str| lines.borrow_mut().push(text.to_owned());
    let mut download = Download::new(stage.path(), headers.path(), &publish);
    download.sample(Duration::from_millis(2999));
    assert!(lines.borrow().is_empty());
    download.sample(Duration::from_secs(3));
    download.sample(Duration::from_secs(4));
    assert_eq!(*lines.borrow(), ["Downloading orch  1 MB"]);
}
