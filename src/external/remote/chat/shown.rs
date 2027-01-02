use super::{
    DeviceId, Hub, Id, Result, Runtime, STALE, Source,
    page::{Stamp, boundary},
};
use crate::domain::remote::chat::{
    Record,
    sent::{Attachment, ChatShown},
};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    time::SystemTime,
};

const LINE: u64 = 128 * 1024;

pub(in crate::external::remote) struct Selection {
    pub(super) source: Source,
    pub(super) stamp: Stamp,
}

pub(in crate::external::remote) struct Picture {
    pub file: Attachment,
    pub sent: Option<SystemTime>,
    pub key: String,
}

impl Hub {
    pub(in crate::external::remote) fn selected(
        &self,
        who: (DeviceId, Id),
        r: &ChatShown,
    ) -> Result<Selection> {
        let mut state = self.lock()?;
        let phone = state.phone(who.0, who.1, &r.lease)?;
        let target = phone
            .target
            .as_ref()
            .filter(|_| phone.epoch == r.epoch)
            .ok_or(STALE)?
            .clone();
        let source = state.source(&target.agent)?.clone();
        let stamp = state
            .cache
            .get(&target.generation)
            .and_then(|c| c.stamp)
            .ok_or(STALE)?;
        if source.binding.runtime != Runtime::Claude
            || source.binding.generation != target.generation
            || format!("{:x}", stamp.generation) != r.generation
        {
            return Err(STALE);
        }
        Ok(Selection { source, stamp })
    }
}

impl Selection {
    pub(in crate::external::remote) fn matches(&self, other: &Self) -> bool {
        self.source == other.source && self.stamp.generation == other.stamp.generation
    }

    fn open(&self) -> Option<std::fs::File> {
        let file = self.source.open().ok()?;
        let now = Stamp::from_file(&file, self.source.binding.generation, Some(self.stamp))?;
        (now.generation == self.stamp.generation).then_some(file)
    }

    pub(in crate::external::remote) fn picture(&self, r: &ChatShown) -> Option<Picture> {
        let (line, offset) = self.line(r)?;
        decode(&line, &self.source.binding.session, offset, r)
    }

    pub(in crate::external::remote) fn unchanged(&self, r: &ChatShown, p: &Picture) -> bool {
        self.line(r).is_some_and(|(line, _)| key(&line, r) == p.key)
    }

    fn line(&self, r: &ChatShown) -> Option<(Vec<u8>, u64)> {
        let mut file = self.open()?;
        let offset = r.item.split_once('-')?.0.parse::<u64>().ok()?;
        if offset != 0 {
            boundary(
                &file,
                &format!("{}:{offset}", r.generation),
                &r.generation,
                file.metadata().ok()?.len(),
            )?;
        }
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut line = Vec::new();
        BufReader::new(file.take(LINE))
            .read_until(b'\n', &mut line)
            .ok()?;
        if !line.ends_with(b"\n") {
            return None;
        }
        Some((line, offset))
    }
}

fn decode(line: &[u8], sid: &str, offset: u64, r: &ChatShown) -> Option<Picture> {
    let value: serde_json::Value = serde_json::from_slice(line).ok()?;
    let mut record = Record::new(offset);
    record.claude(&value, sid);
    let item = record.items.iter().find(|i| i.id == r.item)?;
    if !item.files.as_ref()?.get(r.file)?.show {
        return None;
    }
    let file = record.sent.into_iter().nth(r.file)?;
    let sent = value["timestamp"]
        .as_str()
        .and_then(|s| {
            time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).ok()
        })
        .map(SystemTime::from);
    let key = key(line, r);
    Some(Picture { file, sent, key })
}

fn key(line: &[u8], r: &ChatShown) -> String {
    hex::encode(
        Sha256::new()
            .chain_update(line)
            .chain_update(r.file.to_le_bytes())
            .finalize(),
    )
}
