use jiff::{SignedDuration, ZonedDateTime};

pub(crate) const PICKS: [(&str, &str); 5] = [
    ("15m", "15m"),
    ("1h", "1h"),
    ("2h", "2h"),
    ("4h", "4h"),
    ("tomorrow 9:00", "tomorrow"),
];
pub(crate) const HINT: &str = "use minutes or hours, e.g. 30m or 3h";

pub(crate) fn preset(number: usize, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    let (_, value) = PICKS.get(number.checked_sub(1)?)?;
    if *value == "tomorrow" {
        return now
            .date()
            .tomorrow()
            .ok()?
            .at(9, 0, 0, 0)
            .to_zoned_datetime(now.time_zone().clone())
            .ok();
    }
    typed(value, now)
}
pub(crate) fn typed(text: &str, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    let text = text.trim();
    let scale = match text.chars().last()? {
        'm' | 'M' => 60,
        'h' | 'H' => 3600,
        _ => return None,
    };
    let digits = &text[..text.len() - 1];
    if digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = digits.parse::<i64>().ok().filter(|n| *n > 0)?;
    now.checked_add(SignedDuration::from_secs(n * scale)).ok()
}

#[test]
fn local_tomorrow_and_elapsed_hours() {
    let now: ZonedDateTime = "2026-03-28T23:00:00+01:00[Europe/Madrid]".parse().unwrap();
    assert_eq!(
        preset(5, &now).unwrap().strftime("%F %T%z").to_string(),
        "2026-03-29 09:00:00+0200"
    );
    for (index, s) in [900, 3600, 7200, 14400].into_iter().enumerate() {
        assert_eq!(
            preset(index + 1, &now).unwrap().timestamp().as_second() - now.timestamp().as_second(),
            s
        );
    }
    assert_eq!(typed(" 04H ", &now), preset(4, &now));
    for bad in ["tomorrow", "0m", "1", "3 h", "-1m", "10000m", "é"] {
        assert!(typed(bad, &now).is_none());
    }
}
