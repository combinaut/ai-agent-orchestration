mod large;
use super::{Source, source::Failure};
use crate::domain::remote::chat::{ChatKind, ChatPage, Record, Runtime, opaque};
use std::{
    fs::File,
    os::unix::fs::{FileExt, MetadataExt},
    time::SystemTime,
};

const INPUT: u64 = 65536;
const OUTPUT: usize = 30 * 1024;

#[derive(PartialEq, Eq, Clone, Copy)]
pub(super) struct Stamp {
    identity: u64,
    generation: u64,
    len: u64,
    modified: SystemTime,
}

pub(super) struct Capture {
    pub stamp: Option<Stamp>,
    pub page: ChatPage,
}

impl Stamp {
    fn from_file(file: &File, binding: u64, cached: Option<Self>) -> Option<Self> {
        let meta = file.metadata().ok()?;
        let identity = opaque(&format!("{}:{}:{}", binding, meta.dev(), meta.ino()));
        let generation = match cached.filter(|old| old.identity == identity) {
            Some(old) if meta.len() < old.len => {
                opaque(&format!("{}:{}", old.generation, meta.len()))
            }
            Some(old) => old.generation,
            None => identity,
        };
        Some(Self {
            identity,
            generation,
            len: meta.len(),
            modified: meta.modified().ok()?,
        })
    }
}

impl Source {
    pub(super) fn read(&self, before: Option<&str>, cached: Option<Stamp>) -> Option<Capture> {
        let file = match self.open() {
            Ok(file) => file,
            Err(Failure::Unavailable) => return None,
            Err(Failure::HeaderLimit) => return before.is_none().then(|| self.header_limit()),
        };
        let stamp = Stamp::from_file(&file, self.binding.generation, cached)?;
        if before.is_none() && Some(stamp) == cached {
            return Some(Capture {
                stamp: cached,
                page: self.empty(""),
            });
        }
        let mut page = self.empty(self.binding.status());
        page.generation = format!("{:x}", stamp.generation);
        let end = match before {
            Some(cursor) => boundary(&file, cursor, &page.generation, stamp.len)?,
            None => stamp.len,
        };
        self.window(&file, &mut page, end)?;
        Some(Capture {
            stamp: Some(stamp),
            page,
        })
    }

    fn header_limit(&self) -> Capture {
        let mut page = self.empty("History unavailable");
        let mut row = Record::new(0);
        row.gap("Session header exceeds 64 KiB");
        page.items = row.items;
        Capture { stamp: None, page }
    }

    fn window(&self, file: &File, page: &mut ChatPage, end: u64) -> Option<()> {
        let start = end.saturating_sub(INPUT);
        let mut bytes = vec![0; usize::try_from(end - start).ok()?];
        file.read_exact_at(&mut bytes, start).ok()?;
        if start > 0 && !bytes[..bytes.len() - 1].contains(&b'\n') {
            let mut row = Record::new(end);
            row.gap("Record exceeds the history window");
            row.items[0].id = format!("gap-{end}");
            drop(bytes);
            page.items = row.items;
            page.before =
                large::preceding(file, start).map(|pos| format!("{}:{pos}", page.generation));
        } else {
            self.decode(page, &bytes, start, end);
        }
        Some(())
    }

    pub(super) fn empty(&self, status: &str) -> ChatPage {
        ChatPage {
            generation: format!("{:x}", self.binding.generation),
            items: vec![],
            before: None,
            status: status.into(),
        }
    }

    fn decode(&self, page: &mut ChatPage, bytes: &[u8], start: u64, end: u64) {
        let mut budget = OUTPUT;
        let mut offset = end;
        let mut records = 0;
        for line in bytes.split_inclusive(|b| *b == b'\n').rev() {
            offset -= line.len() as u64;
            if offset == start && start > 0 {
                page.before = Some(format!(
                    "{}:{}",
                    page.generation,
                    offset + line.len() as u64
                ));
                break;
            }
            if !line.ends_with(b"\n") {
                continue;
            }
            let mut row = Record::new(offset);
            self.project(line, &mut row);
            records += 1;
            if records > 512 || !prepend(page, row, &mut budget) {
                page.before = Some(format!(
                    "{}:{}",
                    page.generation,
                    offset + line.len() as u64
                ));
                break;
            }
        }
        page.items.reverse();
    }

    fn project(&self, line: &[u8], row: &mut Record) {
        let Ok(value) = serde_json::from_slice(line) else {
            return row.gap("Unreadable step");
        };
        match self.binding.runtime {
            Runtime::Claude => row.claude(&value, &self.binding.session),
            Runtime::Agy => row.agy(&value),
            Runtime::Codex => row.codex(&value),
        }
    }
}

fn boundary(file: &File, cursor: &str, generation: &str, len: u64) -> Option<u64> {
    let (key, offset) = cursor.split_once(':')?;
    let offset = offset.parse::<u64>().ok()?;
    if key != generation || offset == 0 || offset > len {
        return None;
    }
    let mut byte = [0];
    file.read_exact_at(&mut byte, offset - 1).ok()?;
    (byte == *b"\n").then_some(offset)
}

fn prepend(page: &mut ChatPage, mut row: Record, budget: &mut usize) -> bool {
    if row.items.is_empty() {
        return true;
    }
    let size = serde_json::to_vec(&row.items).map_or(OUTPUT + 1, |v| v.len());
    if size > OUTPUT || row.items.len() > 128 {
        row.items.clear();
        row.gap("Large step unavailable");
        return prepend(page, row, budget);
    }
    if size > *budget || page.items.len() + row.items.len() > 128 {
        return false;
    }
    *budget -= size;
    page.items.extend(row.items.into_iter().rev());
    true
}

pub(super) fn handover(page: &mut ChatPage) {
    let mut row = Record::new(0);
    row.gap("A fresh session took over");
    let mut item = row.items.remove(0);
    item.kind = ChatKind::Handover;
    item.id = "handover".into();
    page.items.insert(0, item);
}
