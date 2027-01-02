use super::{ChatSent, DeviceId, Error, Log, OptionalExtension, Result, Transaction};
use crate::domain::remote::message::{State, Wait, Why};

impl Log {
    pub(in crate::external::remote) fn status(
        &self,
        device: DeviceId,
        ids: &[String],
        now: i64,
    ) -> std::result::Result<Vec<ChatSent>, Error> {
        let device = device.uuid().to_string();
        self.mailbox(|db| {
            super::delivery::expire(db, now)?;
            super::delivery::prune(db, now)?;
            ids.iter().map(|id| one(db, &device, id, now)).collect()
        })
    }
}

pub(super) fn one(db: &Transaction<'_>, device: &str, id: &str, now: i64) -> Result<ChatSent> {
    let row = db
        .query_row(
            "SELECT state,why,delivered,round,changed,role FROM messages WHERE device=?1 AND id=?2",
            (device, id),
            |r| decode(r, id, now),
        )
        .optional()?;
    Ok(row.unwrap_or_else(|| ChatSent {
        id: id.into(),
        pending_role: None,
        state: State::Unknown,
        why: None,
        waits: None,
        at_utc: 0,
    }))
}

fn decode(r: &rusqlite::Row<'_>, id: &str, now: i64) -> Result<ChatSent> {
    let state = match r.get::<_, String>(0)?.as_str() {
        "waiting" => State::Sent,
        "read" => State::Read,
        "not_sent" => State::NotSent,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    let why = match r.get::<_, Option<String>>(1)?.as_deref() {
        Some("expired") => Some(Why::Expired),
        Some("ended") => Some(Why::Ended),
        Some("signed_out") => Some(Why::SignedOut),
        None => None,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    let delivered: bool = r.get(2)?;
    let round: i64 = r.get(3)?;
    let pending_role = (state == State::Sent).then_some(r.get::<_, i64>(5)?.cast_unsigned());
    let waits = if pending_role.is_none() {
        None
    } else if now.saturating_sub(round) >= 600 {
        Some(Wait::Late)
    } else {
        delivered.then_some(Wait::Wake)
    };
    Ok(ChatSent {
        pending_role,
        id: id.into(),
        state,
        why,
        waits,
        at_utc: r.get(4)?,
    })
}

pub(super) fn room(db: &Transaction<'_>, role: i64) -> Result<bool> {
    let sql = "SELECT count(*)<16 AND count(*) FILTER(WHERE role=?1)<4
             FROM messages WHERE state='waiting'";
    let allowed = db.query_row(sql, [role], |r| r.get(0))?;
    if allowed {
        db.execute(
            "DELETE FROM messages WHERE id IN (SELECT id FROM messages WHERE state!='waiting'
             ORDER BY changed,rowid LIMIT max(0,(SELECT count(*) FROM messages)-999))",
            [],
        )?;
    }
    Ok(allowed)
}
