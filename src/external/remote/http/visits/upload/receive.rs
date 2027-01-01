use super::{App, BAD, BUSY, Body, Code, DeviceId, Duration, Id, MIB, Transfer, clock};
use hyper::body::Body as HttpBody;
use std::{future::poll_fn, io::Write, pin::Pin, time::Instant};
use tokio::{runtime::Handle, sync::oneshot, time::timeout};

const IDLE: Duration = Duration::from_secs(30);
const TOTAL: Duration = Duration::from_mins(30);
const TIMEOUT: Code = Code::REQUEST_TIMEOUT;
const FULL: Code = Code::INSUFFICIENT_STORAGE;

pub(super) fn empty_body_size(body: &Body) -> Result<(), Code> {
    (body.size_hint().exact() == Some(0))
        .then_some(())
        .ok_or(BAD)
}

struct Writer {
    app: App,
    device: DeviceId,
    id: Id,
    start: Instant,
    progress: Instant,
    closed: oneshot::Sender<()>,
}

pub(super) async fn run(
    app: App,
    id: Id,
    device: DeviceId,
    body: Body,
    file: Transfer,
) -> Result<u64, Code> {
    let (closed, _live) = oneshot::channel();
    let start = Instant::now();
    let writer = Writer {
        app: app.clone(),
        id,
        device,
        start,
        progress: start,
        closed,
    };
    let work = move || writer.receive(body, file);
    let file = timeout(TOTAL, tokio::task::spawn_blocking(work))
        .await
        .map_err(|_| TIMEOUT)?
        .map_err(|_| BUSY)??;
    let copy = app.clone();
    let publish = move || {
        if start.elapsed() >= TOTAL {
            return Err(TIMEOUT);
        }
        live(&copy, id, device, false)?;
        file.publish()
    };
    app.jobs.run(publish).await.map_err(|_| BUSY)?
}

fn live(app: &App, id: Id, device: DeviceId, wrote: bool) -> Result<(), Code> {
    if !app.auth.paired()?.contains(&device) {
        return Err(Code::UNAUTHORIZED);
    }
    let mut sessions = app.sessions.sessions().map_err(|_| BUSY)?;
    let now = clock::now();
    let remaining = if wrote {
        sessions.touch(id, now, Duration::ZERO)
    } else {
        sessions.remaining(id, now)
    };
    remaining.map(drop).ok_or(Code::UNAUTHORIZED)
}

impl Writer {
    fn receive(mut self, mut body: Body, mut file: Transfer) -> Result<Transfer, Code> {
        let mut out = file.create()?;
        let mut written = 0;

        while let Some(bytes) = Handle::current().block_on(self.read(&mut body, &file))? {
            written = self.write(&file, &mut out, written, &bytes)?;
        }
        if written != file.size {
            return Err(BAD);
        }
        out.sync_all().map_err(|_| FULL)?;
        drop(out);
        file.close()?;
        self.convert(&mut file);
        self.authorized(&file)?;
        Ok(file)
    }

    fn write(
        &mut self,
        file: &Transfer,
        out: &mut std::fs::File,
        mut written: u64,
        bytes: &[u8],
    ) -> Result<u64, Code> {
        for chunk in bytes.chunks(65536) {
            self.check(file)?;
            let end = written + chunk.len() as u64;
            if end > file.size {
                return Err(BAD);
            }
            write_chunk(out, chunk)?;
            if check_disk(written, end) {
                file.check_space(end)?;
            }
            written = end;
            live(&self.app, self.id, self.device, true)?;
            self.progress = Instant::now();
        }
        Ok(written)
    }

    async fn read(
        &self,
        body: &mut Body,
        file: &Transfer,
    ) -> Result<Option<hyper::body::Bytes>, Code> {
        loop {
            self.check(file)?;
            let frame = poll_fn(|cx| Pin::new(&mut *body).poll_frame(cx));
            let Ok(frame) = timeout(Duration::from_millis(200), frame).await else {
                continue;
            };
            let Some(frame) = frame else { return Ok(None) };
            if let Ok(bytes) = frame.map_err(|_| BAD)?.into_data() {
                return Ok(Some(bytes));
            }
        }
    }

    fn check(&self, file: &Transfer) -> Result<(), Code> {
        if expired(self.progress.elapsed(), self.start.elapsed()) {
            return Err(TIMEOUT);
        }
        self.authorized(file)
    }

    fn authorized(&self, file: &Transfer) -> Result<(), Code> {
        if self.start.elapsed() >= TOTAL {
            return Err(TIMEOUT);
        }
        if self.closed.is_closed() || file.cancelled() {
            return Err(Code::CONFLICT);
        }
        live(&self.app, self.id, self.device, false)
    }

    fn convert(&self, file: &mut Transfer) {
        #[cfg(target_os = "macos")]
        if file.preview && super::preview::make(file, || self.authorized(file).is_ok()) {
            return;
        }
        file.preview = false;
    }
}

fn expired(idle: Duration, elapsed: Duration) -> bool {
    idle >= IDLE || elapsed >= TOTAL
}

#[test]
fn upload_time_is_bounded_with_and_without_progress() {
    for (idle, elapsed, expected) in [
        (29, 1799, false),
        (30, 30, true),
        (60, 60, true),
        (1, 1800, true),
        (0, 3600, true),
    ] {
        assert_eq!(
            expired(Duration::from_secs(idle), Duration::from_secs(elapsed)),
            expected
        );
    }
}

fn write_chunk(out: &mut impl Write, chunk: &[u8]) -> Result<(), Code> {
    out.write_all(chunk).map_err(|_| FULL)
}

fn check_disk(written: u64, end: u64) -> bool {
    end / (8 * MIB) != written / (8 * MIB)
}

#[test]
fn upload_disk_rechecks_and_write_errors() {
    for n in 1..=256 {
        assert_eq!(check_disk((n - 1) * 65536, n * 65536), n == 128 || n == 256);
    }
    let mut full = &mut [0u8; 3][..];
    assert_eq!(
        write_chunk(&mut full, b"abcdef"),
        Err(Code::INSUFFICIENT_STORAGE)
    );
}
