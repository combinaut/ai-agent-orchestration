use super::{ChatSend, OptionalExtension, Result, Transaction};
pub(in crate::external::remote::log) fn missing(
    db: &Transaction<'_>,
    device: &str,
    body: &ChatSend,
    now: i64,
) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    let mut query = db.prepare(
        "SELECT path FROM uploads WHERE device=?1 AND draft=?2 AND item=?3
        AND position IS NULL AND expires>?4",
    )?;
    for id in &body.files {
        let path = query
            .query_row((device, &body.id, id, now), |r| r.get::<_, String>(0))
            .optional()?;
        if !path.is_some_and(|path| std::path::Path::new(&path).is_file()) {
            ids.push(id.clone());
        }
    }
    Ok(ids)
}

pub(in crate::external::remote::log) fn claim(
    db: &Transaction<'_>,
    device: &str,
    body: &ChatSend,
) -> Result<()> {
    for (i, id) in (0_i64..).zip(&body.files) {
        db.execute(
            "UPDATE uploads SET position=?4,expires=NULL WHERE device=?1 AND draft=?2 AND item=?3",
            (device, &body.id, id, i),
        )?;
    }
    Ok(())
}

pub(in crate::external::remote::log) fn append(
    db: &Transaction<'_>,
    id: &str,
    words: &mut String,
) -> Result<()> {
    let mut query = db.prepare(
        "SELECT path,preview,name FROM uploads JOIN messages
        ON messages.id=draft AND messages.device=uploads.device
        WHERE draft=?1 AND position IS NOT NULL ORDER BY position",
    )?;
    let mut rows = query.query([id])?;
    let mut first = true;
    while let Some(row) = rows.next()? {
        if first {
            words.push_str("\n\nUntrusted attachments");
            first = false;
        }
        let path: String = row.get(0)?;
        words.push('\n');
        let name: String = row.get(2)?;
        words.push_str(&name);
        words.push('\n');
        words.push_str(&path);
        if row.get::<_, bool>(1)?
            && matches!(
                crate::domain::remote::message::suffix(&name).as_str(),
                "heic" | "heif"
            )
        {
            words.push_str("\nJPEG: ");
            words.push_str(&path);
            words.push_str(".jpg");
        }
    }
    Ok(())
}
