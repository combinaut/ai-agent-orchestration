mod decode;
mod large;
use super::{Source, source::Failure};
use crate::domain::remote::chat::{ChatKind, ChatPage, Record, Runtime, opaque};
use decode::Limits;
use std::{
    fs::File,
    os::unix::fs::{FileExt, MetadataExt},
    time::SystemTime,
};

#[derive(PartialEq, Eq, Clone, Copy)]
pub(super) struct Stamp {
    identity: u64,
    pub(super) generation: u64,
    len: u64,
    modified: SystemTime,
}

pub(super) struct Capture {
    pub stamp: Option<Stamp>,
    pub page: ChatPage,
}

impl Stamp {
    pub(super) fn from_file(file: &File, binding: u64, cached: Option<Self>) -> Option<Self> {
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
        self.window(&file, &mut page, end, Limits::for_read(before.is_some()))?;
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

    fn window(&self, file: &File, page: &mut ChatPage, end: u64, limits: Limits) -> Option<()> {
        let start = end.saturating_sub(limits.input);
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
            self.decode(page, &bytes, start, end, limits);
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

pub(super) fn boundary(file: &File, cursor: &str, generation: &str, len: u64) -> Option<u64> {
    let (key, offset) = cursor.split_once(':')?;
    let offset = offset.parse::<u64>().ok()?;
    if key != generation || offset == 0 || offset > len {
        return None;
    }
    let mut byte = [0];
    file.read_exact_at(&mut byte, offset - 1).ok()?;
    (byte == *b"\n").then_some(offset)
}

pub(super) fn handover(page: &mut ChatPage) {
    let mut row = Record::new(0);
    row.gap("A fresh session took over");
    let mut item = row.items.remove(0);
    item.kind = ChatKind::Handover;
    item.id = "handover".into();
    page.items.insert(0, item);
}
