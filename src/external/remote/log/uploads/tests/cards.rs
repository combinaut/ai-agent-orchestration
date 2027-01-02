use super::*;
use crate::external::remote::log::cards::{SMALL, save};

#[test]
fn preview_budget_accepts_the_last_byte_and_rejects_oversized_images() {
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

#[test]
fn preview_budget_evicts_oldest_first_and_preserves_cards() {
    let (_home, log) = home();
    log.mailbox(|db| {
        db.execute_batch(
            "INSERT INTO cards VALUES('one','a','a','first',1,0,zeroblob(12));
  INSERT INTO cards VALUES('two','b','b','second',2,0,zeroblob(18));
  INSERT INTO cards VALUES('three','c','c','third',3,0,zeroblob(4194274));",
        )
    })
    .unwrap();
    let item = key(1);
    ready(&log, item.clone());
    log.mailbox(|db| {
        save(db, &item, &[1; 13])?;
        let mut q = db.prepare("SELECT length(thumb) FROM cards ORDER BY rowid")?;
        let sizes = q
            .query_map([], |row| row.get::<_, Option<i64>>(0))?
            .collect::<Result<Vec<_>>>()?;
        assert_eq!(sizes, [None, None, Some(4_194_274), Some(13)]);
        Ok(())
    })
    .unwrap();
}

#[test]
fn preview_agent_gets_an_extra_jpeg_only_for_heif_photos() {
    for ext in ["jpg", "jpeg", "png", "pdf", "gif", "webp", "HEIC", "heif"] {
        let (_home, log) = home();
        let item = key(1);
        let Start::Write(mut file) = log
            .start(item.clone(), Operation::Upload(format!("photo.{ext}"), 3))
            .unwrap()
        else {
            panic!()
        };
        file.create().unwrap().write_all(b"abc").unwrap();
        file.close().unwrap();
        fs::write(file.jpeg(), b"preview").unwrap();
        file.preview = true;
        file.publish().unwrap();
        let now = clock::seconds();
        log.send(item.device, &message(), now, || Ok(7)).unwrap();
        let text = log.take(&item.draft, None, now).unwrap().unwrap();
        assert_eq!(
            text.contains("\nJPEG: "),
            matches!(ext, "HEIC" | "heif"),
            "{ext}"
        );
    }
}

#[test]
fn thumbnail_route_accepts_192_kib_and_rejects_one_byte_more() {
    let (_home, log) = home();
    let item = key(1);
    ready(&log, item.clone());
    let now = clock::seconds();
    log.send(item.device, &message(), now, || Ok(7)).unwrap();
    let mut bytes = vec![255; 192 * 1024];
    bytes[1] = 216;
    *bytes.last_mut().unwrap() = 217;
    log.mailbox(|db| save(db, &item, &bytes)).unwrap();
    assert_eq!(
        log.picture(&item, false, now).unwrap().unwrap().len(),
        bytes.len()
    );
    bytes.insert(3, 0);
    log.mailbox(|db| db.execute("UPDATE cards SET thumb=?1", [&bytes]))
        .unwrap();
    assert!(log.picture(&item, false, now).unwrap().is_none());
}
