mod guards;
use super::*;
use crate::domain::remote::message::{ChatSend, State, Wait, Why};
use axum::http::StatusCode as Code;

fn body(n: u64) -> ChatSend {
    ChatSend {
        lease: String::new(),
        epoch: 1,
        id: format!("01234567-1234-4123-8123-{n:012}"),
        text: "green".into(),
        again: false,
        files: vec![],
    }
}
#[test]
fn concurrent_resend_uses_one_row_across_restarts() {
    let h = home(MAX_PAGES);
    let b = body(1);
    let send = || h.log.send(id(), &b, 100, || Ok(u64::MAX)).unwrap();
    std::thread::scope(|s| {
        let other = s.spawn(send);
        assert_eq!(send(), other.join().unwrap());
    });
    let log = Log::new(Folder::open(h.path.clone()).unwrap(), MAX_PAGES);
    let waiting = log.waiting(101).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].role, u64::MAX);
    assert_eq!(log.send(id(), &b, 102, || panic!()).unwrap().at_utc, 100);
    check_retry(&log, &b);
}

fn check_retry(log: &Log, b: &ChatSend) {
    let mut wrong = body(1);
    wrong.text = "blue".into();
    assert_eq!(
        log.send(id(), &wrong, 103, || panic!()),
        Err(Code::UNPROCESSABLE_ENTITY)
    );
    assert_eq!(
        log.status(
            DeviceId::from_random([2; 16]),
            std::slice::from_ref(&b.id),
            104
        )
        .unwrap()[0]
            .state,
        State::Unknown
    );
    assert_eq!(
        log.take(&b.id, None, 105).unwrap().as_deref(),
        Some("green")
    );
    assert_eq!(
        log.send(id(), b, 106, || panic!()).unwrap().state,
        State::Read
    );
}

#[test]
fn busy_retry_and_handover() {
    let h = home(MAX_PAGES);
    let mut b = body(1);
    h.log.send(id(), &b, 1, || Ok(7)).unwrap();
    let row = h.log.waiting(2).unwrap().remove(0);
    assert!(row.due(2, "one", false));
    assert!(h.log.claim(&row, "one", 2).unwrap());
    h.log.woken(&row, 2).unwrap();
    let sent = h.log.send(id(), &b, 3, || panic!()).unwrap();
    assert_eq!(sent.waits, Some(Wait::Wake));
    assert_eq!(sent.activity(|role| role == 7).waits, Some(Wait::Busy));
    let log = Log::new(Folder::open(h.path.clone()).unwrap(), MAX_PAGES);
    let row = log.waiting(901).unwrap().remove(0);
    assert!(!row.due(901, "one", false));
    assert_eq!(
        log.send(id(), &b, 901, || panic!()).unwrap().waits,
        Some(Wait::Late)
    );
    b.again = true;
    assert_eq!(log.send(id(), &b, 902, || panic!()).unwrap().waits, None);
    check_successor(&log, &b);
}

fn check_successor(log: &Log, b: &ChatSend) {
    let row = log.waiting(903).unwrap().remove(0);
    assert!(row.due(903, "two", false));
    assert!(log.claim(&row, "two", 903).unwrap());
    assert_eq!(log.take(&b.id, Some("one"), 904).unwrap(), None);
    assert!(log.take(&b.id, Some("two"), 904).unwrap().is_some());
    assert!(!log.claim(&row, "two", 905).unwrap());
}

#[test]
fn waiting_limits_and_expiration() {
    let h = home(MAX_PAGES);
    for n in 0..64 {
        let result = h.log.send(id(), &body(n), 1, || Ok(n / 8));
        assert_eq!(result.is_ok(), n < 32 && n % 8 < 4);
    }
    assert_eq!(
        h.log.send(id(), &body(33), 1, || Ok(6)),
        Err(Code::TOO_MANY_REQUESTS)
    );
    assert!(h.log.waiting(172_800).unwrap().is_empty());
    assert_eq!(
        h.log.status(id(), &[body(0).id], 172_800).unwrap()[0].why,
        Some(Why::Expired)
    );
}

#[test]
fn ending_access_clears_words() {
    for event in [Event::SignedOut(id()), Event::LockedOut(id())] {
        let h = home(MAX_PAGES);
        let b = body(1);
        h.log.send(id(), &b, 100, || Ok(7)).unwrap();
        h.log.write(event).unwrap();
        assert_eq!(h.log.take(&b.id, None, 101).unwrap(), None);
        assert_eq!(
            h.log.status(id(), &[b.id], 102).unwrap()[0].why,
            Some(Why::SignedOut)
        );
    }
}

#[test]
fn retention_evicts_only_finished_ids() {
    let h = home(MAX_PAGES);
    h.log.send(id(), &body(1), 1, || Ok(1)).unwrap();
    h.log
        .mailbox(|db| {
            db.execute_batch(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<2000)
 INSERT INTO messages(id,device,role,state,wakes,made,changed)
 SELECT i,'d',1,'read',1,i,i FROM n",
            )
        })
        .unwrap();
    h.log.send(id(), &body(2), 2001, || Ok(1)).unwrap();
    let sql = "SELECT count(*),min(changed) FILTER(WHERE state='read') FROM messages";
    let totals = |r: &rusqlite::Row<'_>| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?));
    let count = || h.log.mailbox(|db| db.query_row(sql, [], totals)).unwrap();
    assert_eq!(count(), (1000, Some(1003)));
    assert_eq!(h.log.waiting(2002).unwrap().len(), 2);
    h.log.waiting(1_209_600).unwrap();
    assert_eq!(count(), (2, None));
}

#[test]
fn full_log_accepts_nothing() {
    let h = home(11);
    h.log.write(Event::Started).unwrap();
    let sql = "INSERT INTO events(time,event) VALUES(1,zeroblob(3500) || 'x')";
    while h.log.mailbox(|db| db.execute(sql, [])).is_ok() {}
    let mut msg = body(1);
    msg.text = "x".repeat(4096);
    assert_eq!(
        h.log.send(id(), &msg, 1, || Ok(1)),
        Err(Code::SERVICE_UNAVAILABLE)
    );
    assert!(h.log.waiting(2).unwrap().is_empty());
}

#[test]
fn missing_role_and_off_cancel_unread_rows() {
    let h = home(MAX_PAGES);
    for n in 1..=2 {
        h.log.send(id(), &body(n), 1, || Ok(n)).unwrap();
    }
    h.log.ended(&body(1).id, 61).unwrap();
    h.log.cancel_all().unwrap();
    let ids = [body(2).id, body(1).id, body(2).id];
    let result = h.log.status(id(), &ids, 62).unwrap();
    assert_eq!(result[0].why, Some(Why::SignedOut));
    assert_eq!(result[1].why, Some(Why::Ended));
    assert_eq!(result[2], result[0]);
    for id in ids {
        assert!(h.log.take(&id, None, 62).unwrap().is_none());
    }
}

#[test]
fn failed_attempts_count_without_reporting_delivery() {
    let h = home(MAX_PAGES);
    let b = body(1);
    let send = |now| h.log.send(id(), &b, now, || Ok(7)).unwrap();
    assert_eq!(send(1).waits, None);
    for now in [2, 32, 212] {
        let row = h.log.waiting(now).unwrap().remove(0);
        assert!(row.due(now, "one", true));
        assert!(h.log.claim(&row, "one", now).unwrap());
        assert_eq!(send(now).waits, None);
    }
    assert!(!h.log.waiting(600).unwrap()[0].due(600, "one", true));
    assert_eq!(send(601).waits, Some(Wait::Late));
}
