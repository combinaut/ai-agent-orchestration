use super::*;
use crate::external::remote::log::cards::{SMALL, save};

#[test]
fn preview_budget_accepts_the_last_byte_and_rejects_overflow() {
    let (_home, log) = home();
    let item = key(1);
    ready(&log, item.clone());
    log.mailbox(|db| {
        let size = || {
            db.query_row(
                "SELECT coalesce(length(thumb),0) FROM cards WHERE device=?1",
                [item.device.uuid().to_string()],
                |r| r.get::<_, i64>(0),
            )
        };
        let bytes = vec![1; usize::try_from(SMALL).unwrap()];
        save(db, &item, &[bytes.as_slice(), &[0]].concat())?;
        assert_eq!(size()?, 0);
        db.execute(
            "INSERT INTO cards VALUES('test','a','b','a',1,0,zeroblob(4194304-?1))",
            [SMALL.cast_signed()],
        )?;
        save(db, &item, &bytes)?;
        assert_eq!(size()?, SMALL.cast_signed());
        db.execute("UPDATE cards SET thumb=NULL WHERE device!='test'", [])?;
        db.execute(
            "UPDATE cards SET thumb=zeroblob(4194304) WHERE device='test'",
            [],
        )?;
        save(db, &item, &[1])?;
        assert_eq!(size()?, 0);
        Ok(())
    })
    .unwrap();
}

#[test]
fn preview_expiry_precedes_cleanup_and_pruning_removes_the_thumbnail() {
    let (_home, log) = home();
    let item = key(1);
    let mut file = begin(&log, item.clone());
    file.create().unwrap().write_all(b"abc").unwrap();
    file.close().unwrap();
    let jpg = vec![255, 216, 255, 0, 255, 217];
    fs::write(file.jpeg(), &jpg).unwrap();
    file.preview = true;
    file.thumb = Some(jpg.clone());
    file.publish().unwrap();
    let now = clock::seconds();
    log.send(item.device, &message(), now, || Ok(7)).unwrap();
    log.take(&item.draft, None, now).unwrap().unwrap();
    let restart = Log::new(log.folder.clone(), MAX_PAGES);
    let picture = |large, age| restart.picture(&item, large, now + age).unwrap();
    assert_eq!(picture(true, 86399), Some(jpg.clone()));
    assert_eq!(picture(true, 86400), None);
    assert_eq!(picture(false, 86400), Some(jpg));
    restart.waiting(now + 604_800).unwrap();
    let count = restart
        .mailbox(|db| db.query_row("SELECT count(*) FROM cards", [], |r| r.get::<_, i64>(0)))
        .unwrap();
    assert_eq!(count, 0);
}
