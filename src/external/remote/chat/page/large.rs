use super::{ChatPage, File, FileExt, Limits, Record, Source};
use crate::domain::remote::chat::Compact;
use std::io;
use std::time::{Duration, Instant};

const BLOCK: usize = 64 * 1024;
const MAX_SCAN: u64 = 32 * 1024 * 1024;
const MAX_RECORD: u64 = 24 * 1024 * 1024;
const TIME: Duration = Duration::from_millis(500);
pub(super) const TOO_LARGE: &str = "A message is too large to show here";

impl Source {
    pub(super) fn large(
        &self,
        file: &File,
        page: &mut ChatPage,
        end: u64,
        limits: Limits,
        complete: bool,
    ) -> Option<()> {
        let mut reader = Reader {
            file,
            deadline: Instant::now() + TIME,
            scratch: vec![0; BLOCK],
        };
        let start = reader.start(end - limits.input).ok()?;
        if let Some(at) = start.filter(|&at| at > 0) {
            page.before = Some(format!("{}:{at}", page.generation));
        }
        if !complete {
            return Some(());
        }
        let mut row = Record::new(start.unwrap_or(end));
        row.home = self.home.clone();
        if let Some(at) = start.filter(|&at| end - at <= MAX_RECORD)
            && let Some(line) = reader
                .compact(at, end, usize::try_from(limits.input).ok()?)
                .ok()?
        {
            self.project(&line, &mut row);
        } else {
            row.gap(TOO_LARGE);
            row.items[0].id = format!("gap-{end}");
        }
        limits.single(page, row);
        Some(())
    }
}

struct Reader<'a> {
    file: &'a File,
    deadline: Instant,
    scratch: Vec<u8>,
}

impl Reader<'_> {
    fn block(&mut self, at: u64, count: u64) -> io::Result<&[u8]> {
        if Instant::now() >= self.deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let count = usize::try_from(count).map_err(io::Error::other)?;
        let bytes = &mut self.scratch[..count];
        self.file.read_exact_at(bytes, at)?;
        Ok(bytes)
    }

    fn start(&mut self, mut end: u64) -> io::Result<Option<u64>> {
        let floor = end.saturating_sub(MAX_SCAN);
        while end > floor {
            let count = (end - floor).min(BLOCK as u64);
            end -= count;
            let block = self.block(end, count)?;
            if let Some(i) = block.iter().rposition(|&b| b == b'\n') {
                return Ok(Some(end + i as u64 + 1));
            }
        }
        Ok((floor == 0).then_some(0))
    }

    fn compact(&mut self, mut at: u64, end: u64, limit: usize) -> io::Result<Option<Vec<u8>>> {
        let mut line = Compact::default();
        while at < end {
            let count = (end - at).min(BLOCK as u64);
            if !line.feed(self.block(at, count)?, limit) {
                return Ok(None);
            }
            at += count;
        }
        Ok(Some(line.bytes))
    }
}

#[test]
fn reverse_search_stops_before_an_older_newline() {
    use std::io::Write;
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(b"\n").unwrap();
    file.set_len(32 * 1024 * 1024 + 1).unwrap();
    let mut reader = Reader {
        file: &file,
        deadline: Instant::now() + Duration::from_secs(10),
        scratch: vec![0; BLOCK],
    };
    assert_eq!(reader.start(file.metadata().unwrap().len()).unwrap(), None);
}

#[test]
fn expired_reads_stop_in_both_directions() {
    let file = tempfile::tempfile().unwrap();
    file.set_len(10).unwrap();
    let mut reader = Reader {
        file: &file,
        deadline: Instant::now(),
        scratch: vec![0; BLOCK],
    };
    assert_eq!(
        reader.start(10).unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    assert_eq!(
        reader.compact(0, 10, 10).unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
}
