use super::{
    DeviceId, Error, Log, Transaction,
    uploads::{Key, jpeg},
};
use crate::domain::remote::message::{MIB, suffix};
use rusqlite::{OptionalExtension, Result, params};
use serde::Serialize;
use std::{fs, io::Read, os::unix::fs::OpenOptionsExt, path::Path};

pub(in crate::external::remote) const SMALL: u64 = 192 * 1024;

pub(super) fn migrate(db: &Transaction<'_>) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE cards(
            device TEXT, draft TEXT, item TEXT, name TEXT NOT NULL, size INTEGER NOT NULL,
            position INTEGER, thumb BLOB, PRIMARY KEY(device,draft,item)
        ) STRICT;
        INSERT INTO cards SELECT device,draft,item,name,size,position,NULL FROM uploads;
        CREATE TRIGGER card_ready AFTER INSERT ON uploads BEGIN
            INSERT INTO cards VALUES(NEW.device,NEW.draft,NEW.item,NEW.name,NEW.size,NULL,NULL);
        END;
        CREATE TRIGGER card_sent AFTER UPDATE OF position ON uploads BEGIN
            UPDATE cards SET position=NEW.position
            WHERE device=NEW.device AND draft=NEW.draft AND item=NEW.item;
        END;
        CREATE TRIGGER card_cancel AFTER DELETE ON uploads WHEN OLD.position IS NULL BEGIN
            DELETE FROM cards WHERE device=OLD.device AND draft=OLD.draft AND item=OLD.item;
        END;
        CREATE TRIGGER card_prune AFTER DELETE ON messages BEGIN
            DELETE FROM cards WHERE device=OLD.device AND draft=OLD.id AND position IS NOT NULL;
        END;
        PRAGMA user_version=4;",
    )
}

pub(super) fn save(db: &Transaction<'_>, key: &Key, bytes: &[u8]) -> Result<()> {
    let len = i64::try_from(bytes.len()).map_err(|_| rusqlite::Error::InvalidQuery)?;
    if len > SMALL.cast_signed() {
        return Ok(());
    }
    db.execute(
        "WITH newest AS (
            SELECT rowid AS id, sum(length(thumb)) OVER (ORDER BY rowid DESC) AS used
            FROM cards WHERE thumb IS NOT NULL
         )
         UPDATE cards SET thumb=NULL WHERE rowid IN (SELECT id FROM newest WHERE used>?1)",
        [4 * MIB.cast_signed() - len],
    )?;
    db.execute(
        "UPDATE cards SET thumb=?4 WHERE device=?1 AND draft=?2 AND item=?3",
        params![key.device.uuid().to_string(), key.draft, key.item, bytes],
    )?;
    Ok(())
}

#[derive(Serialize)]
pub(in crate::external::remote) struct Group {
    id: String,
    files: Vec<Card>,
}
#[derive(Serialize)]
struct Card {
    id: String,
    name: String,
    kind: String,
    size: i64,
    preview: bool,
    gone: bool,
}

const JOIN: &str = " FROM cards c JOIN messages m ON m.device=c.device AND m.id=c.draft
 LEFT JOIN uploads u ON u.device=c.device AND u.draft=c.draft AND u.item=c.item AND u.position IS NOT NULL
 AND (u.expires IS NULL OR u.expires>?3)
 WHERE c.device=?1 AND c.draft=?2 AND c.position IS NOT NULL";

impl Log {
    pub(in crate::external::remote) fn cards(
        &self,
        device: DeviceId,
        ids: Vec<String>,
        now: i64,
    ) -> std::result::Result<Vec<Group>, Error> {
        let device = device.uuid().to_string();
        let fields = "SELECT c.item,c.name,c.size,c.thumb IS NOT NULL,u.path";
        let sql = format!("{fields} {JOIN} ORDER BY c.position LIMIT 4");
        self.mailbox(|db| {
            let mut q = db.prepare(&sql)?;
            ids.into_iter()
                .map(|id| {
                    let files = q
                        .query_map((&device, &id, now), decode)?
                        .collect::<Result<_>>()?;
                    Ok(Group { id, files })
                })
                .collect()
        })
    }

    pub(in crate::external::remote) fn picture(
        &self,
        key: &Key,
        large: bool,
        now: i64,
    ) -> std::result::Result<Option<Vec<u8>>, Error> {
        let source = if large {
            "CASE WHEN u.preview THEN u.path END".to_owned()
        } else {
            format!("CASE WHEN length(c.thumb)<={SMALL} THEN c.thumb END")
        };
        let sql = format!("SELECT {source} {JOIN} AND c.item=?4");
        let value = self.mailbox(|db| {
            db.query_row(
                &sql,
                params![key.device.uuid().to_string(), key.draft, now, key.item],
                |r| r.get::<_, rusqlite::types::Value>(0),
            )
            .optional()
        })?;
        let bytes = match value {
            Some(rusqlite::types::Value::Blob(bytes)) if !large => Some(bytes),
            Some(rusqlite::types::Value::Text(path)) if large => {
                self.read_picture(Path::new(&path))
            }
            _ => None,
        };
        Ok(bytes.filter(|b| b.starts_with(&[255, 216, 255]) && b.ends_with(&[255, 217])))
    }

    fn read_picture(&self, path: &Path) -> Option<Vec<u8>> {
        let dir = self.directory().ok()?;
        if path.parent() != Some(dir.as_path()) {
            return None;
        }
        let flags = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(flags.bits().cast_signed())
            .open(jpeg(path))
            .ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > 2 * MIB {
            return None;
        }
        let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).ok()?);
        file.take(2 * MIB + 1).read_to_end(&mut bytes).ok()?;
        (bytes.len() as u64 <= 2 * MIB).then_some(bytes)
    }
}

fn decode(r: &rusqlite::Row<'_>) -> Result<Card> {
    let name: String = r.get(1)?;
    let path: Option<String> = r.get(4)?;
    Ok(Card {
        id: r.get(0)?,
        kind: suffix(&name),
        name,
        size: r.get(2)?,
        preview: r.get(3)?,
        gone: !path.is_some_and(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file())),
    })
}
