use super::*;

const RECEIVER: fn(&str) -> Option<String> = |_| Some("session".into());

fn delivered(review: &mut Review, batch: &[Question], now: i64) {
    review.reserve(batch, "session", now);
    review.finish(batch, now, true);
}

fn wait(id: &str, generation: i64) -> Question {
    Question {
        id: id.into(),
        owner: "w1".into(),
        generation,
    }
}

#[test]
fn only_the_delivered_batch_starts_a_clock() {
    let mut review = Review::default();
    let live = [wait("first", 0), wait("second", 0), wait("later", 1)];
    let now = 2 * DAY;
    assert_eq!(review.observe(&live, now, RECEIVER), ["w1"]);
    delivered(&mut review, &live[..2], now);
    assert_eq!(
        review.observe(&live, now + DAY - 1, RECEIVER),
        Vec::<String>::new()
    );
    assert!(!review.entries.contains_key("later"));
    assert_eq!(review.observe(&live, now + DAY, RECEIVER), ["w1"]);
    assert!(review.due(&live[2], now + DAY));
    assert!(!review.due(&live[0], now + DAY));
}

#[test]
fn confirmation_restarts_the_two_day_interval() {
    let mut review = Review::default();
    let q = wait("first", 0);
    delivered(&mut review, std::slice::from_ref(&q), 2 * DAY);
    assert!(review.keep(&q, 2 * DAY + 1));
    assert!(!review.due(&q, 4 * DAY));
    assert!(review.due(&q, 4 * DAY + 1));
}

#[test]
fn a_long_gap_and_a_short_outage_charge_no_live_time() {
    let mut review = Review::default();
    let live = [wait("first", 0)];
    delivered(&mut review, &live, 2 * DAY);
    review.observe(&live, 3 * DAY, RECEIVER);
    review.observe(&[], 3 * DAY + 30, RECEIVER);
    review.observe(&live, 3 * DAY + 60, RECEIVER);
    assert_eq!(review.entries["first"].elapsed, 0);
}

#[test]
fn failed_attempts_are_spaced() {
    let mut review = Review::default();
    let live = [wait("first", 0)];
    let now = 2 * DAY;
    assert_eq!(review.observe(&live, now, RECEIVER), ["w1"]);
    assert_eq!(
        review.observe(&live, now + RETRY - 1, RECEIVER),
        Vec::<String>::new()
    );
    assert_eq!(review.observe(&live, now + RETRY, RECEIVER), ["w1"]);
    assert!(review.entries.is_empty());
}

#[test]
fn failed_reservation_allows_retry_after_backoff() {
    let mut review = Review::default();
    let live = [wait("first", 0)];
    let now = 2 * DAY;
    review.observe(&live, now, RECEIVER);
    review.reserve(&live, "session", now);
    review.finish(&live, now, false);
    assert_eq!(review.observe(&live, now + RETRY, RECEIVER), ["w1"]);
}

#[test]
fn missing_binding_retries_grow_to_one_per_day_across_restarts() {
    let mut review = Review::default();
    let live = [wait("first", 0)];
    let mut now = 2 * DAY;
    for delay in [900, 1800, 3600, 7200, 14400, 28800, 57600, DAY, DAY] {
        assert_eq!(review.observe(&live, now, RECEIVER), ["w1"]);
        review.unbound("w1", now);
        review = serde_json::from_value(serde_json::to_value(review).unwrap()).unwrap();
        assert_eq!(
            review.observe(&live, now + delay - 1, RECEIVER),
            Vec::<String>::new()
        );
        now += delay;
    }
    assert_eq!(review.observe(&live, now, RECEIVER), ["w1"]);
}

#[test]
fn expired_wait_stays_hidden_after_replacement() {
    let mut review = Review::default();
    let live = [wait("first", 0)];
    delivered(&mut review, &live, 2 * DAY);
    for now in (2 * DAY..=3 * DAY).step_by(60) {
        review.observe(&live, now, RECEIVER);
    }
    assert!(!review.visible("first"));
    assert_eq!(
        review.observe(&live, 3 * DAY + 60, |_| Some("next".into())),
        Vec::<String>::new()
    );
    assert!(!review.visible("first"));
}

#[test]
fn missing_receiver_pauses_the_clock() {
    let mut review = Review::default();
    let live = [wait("first", 0)];
    delivered(&mut review, &live, 2 * DAY);
    review.observe(&live, 2 * DAY + 60, |_| None);
    review.observe(&live, 2 * DAY + 120, RECEIVER);
    assert_eq!(review.entries["first"].elapsed, 0);
}

#[test]
fn replacements_every_twenty_hours_preserve_live_time() {
    let mut review = Review::default();
    let live = [wait("first", 0)];
    delivered(&mut review, &live, 2 * DAY);
    let mut asked = "session";
    for minute in 0..=2400 {
        let now = 2 * DAY + minute * 60;
        let session = match minute / 1200 {
            0 => "session",
            1 => "next",
            _ => "third",
        };
        if !review
            .observe(&live, now, |_| Some(session.into()))
            .is_empty()
        {
            assert_eq!(minute, 1440);
            review.reserve(&live, session, now);
            review.finish(&live, now, true);
            asked = session;
        }
        if !review.visible("first") {
            assert_eq!(asked, session);
            assert_eq!(minute, 1681);
            return;
        }
    }
    panic!("wait never expired");
}

#[test]
fn chat_turn_holds_only_older_asks_until_keep() {
    let mut review = Review::default();
    let q = wait("question", 10);
    review.prompt(&q, 9, true);
    assert!(!review.held(&q.id));
    review.prompt(&q, 12, false);
    assert!(review.held(&q.id));
    assert!(!review.due(&q, 13));
    review.prompt(&q, 12, true);
    assert!(review.due(&q, 14));
    delivered(&mut review, std::slice::from_ref(&q), 14);
    assert!(!review.due(&q, 15));
    assert!(review.keep(&q, 16));
    review.prompt(&q, 12, true);
    assert!(!review.held(&q.id));
    review.prompt(&q, 18, true);
    assert!(review.held(&q.id));
    assert!(review.due(&q, 19));
}

#[test]
fn unresolved_chat_checks_repeat_daily() {
    let mut review = Review::default();
    let live = [wait("question", 10)];
    review.prompt(&live[0], 12, true);
    delivered(&mut review, &live, 14);
    assert_eq!(
        review.observe(&live, DAY + 13, RECEIVER),
        Vec::<String>::new()
    );
    assert_eq!(review.observe(&live, DAY + 14, RECEIVER), ["w1"]);
}
