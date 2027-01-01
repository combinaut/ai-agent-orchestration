use super::{Dir, Failure, File, Path, directory, regular, root};
use std::io::{BufRead, BufReader, Read};

pub(super) fn locate(base: &Path, sid: &str) -> Option<File> {
    let sessions = directory(&root(base)?, "sessions")?;
    let suffix = format!("-{sid}.jsonl");
    let mut scan = Scan {
        suffix: &suffix,
        file: None,
    };
    if let Some(day) = session_day(sid) {
        for date in [day.previous_day(), Some(day), day.next_day()]
            .into_iter()
            .flatten()
        {
            scan.day(&sessions, date)?;
        }
    } else {
        scan.visit(&sessions, 0)?;
    }
    scan.file
}

pub(super) fn verify(mut file: File, sid: &str) -> Result<File, Failure> {
    const LIMIT: u64 = 65536;
    let mut line = Vec::new();
    BufReader::new((&mut file).take(LIMIT))
        .read_until(b'\n', &mut line)
        .map_err(|_| Failure::Unavailable)?;
    if line.len() as u64 == LIMIT && !line.ends_with(b"\n") {
        return Err(Failure::HeaderLimit);
    }
    let head: serde_json::Value =
        serde_json::from_slice(&line).map_err(|_| Failure::Unavailable)?;
    (head["type"] == "session_meta" && head["payload"]["id"] == sid)
        .then_some(file)
        .ok_or(Failure::Unavailable)
}

fn session_day(sid: &str) -> Option<time::Date> {
    let id = uuid::Uuid::parse_str(sid).ok()?;
    if id.get_version_num() != 7 {
        return None;
    }
    let millis = i64::try_from(id.as_u128() >> 80).ok()?;
    Some(
        time::OffsetDateTime::from_unix_timestamp(millis / 1000)
            .ok()?
            .date(),
    )
}

struct Scan<'a> {
    suffix: &'a str,
    file: Option<File>,
}

impl Scan<'_> {
    fn day(&mut self, sessions: &File, date: time::Date) -> Option<()> {
        let (year, month, day) = date.to_calendar_date();
        let dir = directory(sessions, &format!("{year:04}"))
            .and_then(|year| directory(&year, &format!("{:02}", u8::from(month))))
            .and_then(|month| directory(&month, &format!("{day:02}")));
        if let Some(dir) = dir {
            self.visit(&dir, 3)?;
        }
        Some(())
    }

    fn visit(&mut self, dir: &File, depth: u8) -> Option<()> {
        for entry in Dir::read_from(dir).ok()? {
            let entry = entry.ok()?;
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            self.entry(dir, depth, name)?;
        }
        Some(())
    }

    fn entry(&mut self, dir: &File, depth: u8, name: &str) -> Option<()> {
        if name.starts_with("rollout-") && name.ends_with(self.suffix) {
            if self.file.is_some() {
                return None;
            }
            self.file = Some(regular(dir, name)?);
        } else if depth < 3 && name.bytes().all(|b| b.is_ascii_digit()) {
            self.visit(&directory(dir, name)?, depth + 1)?;
        }
        Some(())
    }
}
