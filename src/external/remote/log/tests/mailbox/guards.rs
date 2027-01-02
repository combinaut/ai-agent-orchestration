use super::*;

#[test]
fn stale_wake_count_cannot_claim_twice() {
    let h = home(MAX_PAGES);
    h.log.send(id(), &body(1), 1, || Ok(7)).unwrap();
    let old = h.log.waiting(1).unwrap().remove(0);
    assert!(h.log.claim(&old, "one", 1).unwrap());
    assert!(!h.log.claim(&old, "two", 2).unwrap());
}

#[test]
fn a_new_round_rejects_the_first_claim_of_the_old_round() {
    let h = home(MAX_PAGES);
    let mut b = body(1);
    h.log.send(id(), &b, 1, || Ok(7)).unwrap();
    let old = h.log.waiting(1).unwrap().remove(0);
    b.again = true;
    h.log.send(id(), &b, 601, || panic!()).unwrap();
    assert!(!h.log.claim(&old, "one", 601).unwrap());
    let current = h.log.waiting(601).unwrap().remove(0);
    assert!(h.log.claim(&current, "two", 601).unwrap());
}

#[test]
fn send_again_requires_ten_minutes_in_each_round() {
    let h = home(MAX_PAGES);
    let mut b = body(1);
    h.log.send(id(), &b, 1, || Ok(7)).unwrap();
    b.again = true;
    for start in [1, 601] {
        let row = h.log.waiting(start).unwrap().remove(0);
        assert!(h.log.claim(&row, "one", start).unwrap());
        let wakes = |now| {
            h.log.send(id(), &b, now, || panic!()).unwrap();
            h.log.waiting(now).unwrap()[0].wakes
        };
        assert_eq!(wakes(start + 599), 1);
        assert_eq!(wakes(start + 600), 0);
    }
}

#[test]
fn take_clears_overflow_pages_and_journal() {
    for mode in ["delete", "wal"] {
        let h = home(MAX_PAGES);
        let mut b = body(1);
        b.text = "x".repeat(4000);
        h.log.send(id(), &b, 1, || Ok(7)).unwrap();
        Connection::open(h.path.join(FILE))
            .unwrap()
            .pragma_update(None, "journal_mode", mode)
            .unwrap();
        let contains = |file| {
            let bytes = fs::read(h.path.join(file)).unwrap();
            bytes.windows(64).any(|w| w == &b.text.as_bytes()[..64])
        };
        assert!(contains(FILE));
        assert_eq!(h.log.take(&b.id, None, 2).unwrap().as_ref(), Some(&b.text));
        assert!(!contains(FILE), "{mode}");
        assert!(!h.path.join("log.db-wal").exists());
    }
}

#[test]
fn locked_sign_out_cancels_only_the_affected_device_once() {
    let h = home(MAX_PAGES);
    let other = DeviceId::from_random([2; 16]);
    h.log.send(id(), &body(1), 1, || Ok(7)).unwrap();
    h.log.send(other, &body(2), 1, || Ok(8)).unwrap();
    let stale = h.log.waiting(2).unwrap().remove(0);
    let lock = h.log.connect().unwrap();
    lock.execute_batch("BEGIN EXCLUSIVE").unwrap();
    h.log.sign_out(id()).unwrap();
    drop(lock);
    assert!(!h.log.claim(&stale, "one", 3).unwrap());
    assert!(h.log.take(&body(2).id, None, 3).unwrap().is_some());
    h.log.send(id(), &body(3), 4, || Ok(7)).unwrap();
    assert!(h.log.take(&body(3).id, None, 5).unwrap().is_some());
}

#[test]
fn damaged_sign_out_cancels_waiting_messages_once() {
    for bytes in [b"".as_slice(), b"?", &[0; 1025], b"[]"] {
        let h = home(MAX_PAGES);
        h.log.send(id(), &body(1), 1, || Ok(7)).unwrap();
        h.log.folder.replace("signed-out.json", bytes).unwrap();
        if bytes == b"[]" {
            fs::set_permissions(
                h.path.join("signed-out.json"),
                fs::Permissions::from_mode(0o644),
            )
            .unwrap();
        }
        assert!(h.log.take(&body(1).id, None, 2).unwrap().is_none());
        assert_eq!(fs::read(h.path.join("signed-out.json.bad")).unwrap(), bytes);
        h.log.send(id(), &body(2), 3, || Ok(7)).unwrap();
        assert!(h.log.take(&body(2).id, None, 4).unwrap().is_some());
    }
}

#[test]
fn full_log_keeps_status_and_wake_queries_available_after_sign_out() {
    let h = home(8);
    h.log.send(id(), &body(1), 1, || Ok(7)).unwrap();
    while h.log.write(Event::SignedIn(id())).is_ok() {}
    h.log.sign_out(id()).unwrap();
    let status = h.log.status(id(), &[body(1).id], 2).unwrap();
    assert_eq!(status[0].why, Some(Why::SignedOut));
    assert!(h.log.waiting(2).unwrap().is_empty());
}

#[test]
fn pending_sign_out_refuses_a_write_over_one_kib() {
    let h = home(MAX_PAGES);
    let ids: Vec<_> = (2..28).map(|n| DeviceId::from_random([n; 16])).collect();
    let bytes = serde_json::to_vec(&ids).unwrap();
    h.log.folder.replace("signed-out.json", &bytes).unwrap();
    fs::create_dir(h.path.join(FILE)).unwrap();
    assert!(h.log.sign_out(id()).is_err());
    assert_eq!(fs::read(h.path.join("signed-out.json")).unwrap(), bytes);
}

#[test]
fn failed_mailbox_transaction_keeps_the_damaged_file_until_commit() {
    let h = home(MAX_PAGES);
    h.log.send(id(), &body(1), 1, || Ok(7)).unwrap();
    h.log.folder.replace("signed-out.json", b"?").unwrap();
    let failed = h.log.mailbox::<()>(|_| Err(rusqlite::Error::InvalidQuery));
    assert!(failed.is_err());
    assert!(h.path.join("signed-out.json").exists());
    assert!(h.log.waiting(2).unwrap().is_empty());
}

#[test]
fn unavailable_sign_out_lock_names_the_pending_file() {
    let h = home(MAX_PAGES);
    h.log.folder.replace("signed-out.json", b"?").unwrap();
    let guard = h.log.folder.open_or_create("signed-out.lock").unwrap();
    guard.try_lock().unwrap();
    let error = h.log.take(&body(1).id, None, 2).unwrap_err().to_string();
    assert!(error.contains("signed-out.json"), "{error}");
    assert!(!error.contains("log.db"), "{error}");
}

#[test]
fn each_sent_wake_matches_until_the_session_changes() {
    use crate::external::{native_message, remote::peers};
    use sha2::{Digest, Sha256};
    let h = home(MAX_PAGES);
    let body = body(1);
    h.log.send(id(), &body, 1, || Ok(7)).unwrap();
    let wake = |attempt| {
        let notice = peers::notice(&body.id, attempt).unwrap();
        Sha256::digest(native_message::watcher_message(&notice).as_bytes())
    };
    for (n, session) in [(1, "one"), (2, "one"), (3, "two")] {
        let row = h.log.waiting(n).unwrap().remove(0);
        assert!(h.log.claim(&row, session, n).unwrap());
    }
    let db = h.log.connect().unwrap();
    let digests: Vec<Vec<u8>> = db
        .prepare("SELECT digest FROM wakes")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(digests, [wake(3).to_vec()]);
    drop(db);
    assert!(h.log.take(&body.id, Some("two"), 5).unwrap().is_some());
    let db = h.log.connect().unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM wakes", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        0
    );
}
