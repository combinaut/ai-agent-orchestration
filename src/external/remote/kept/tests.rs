use super::*;

fn stamp(calendar: u64, machine: u64) -> Stamp {
    Stamp { calendar, machine }
}

#[test]
fn the_longer_of_two_clocks_counts() {
    let written = stamp(10_000, 500);
    for (now, elapsed) in [
        (stamp(10_060, 560), Some(60)),
        (stamp(90_000, 560), Some(80_000)),
        (stamp(10_001, 8500), Some(8000)),
        (stamp(10_001, 400), Some(400)),
        (stamp(9_999, 560), None),
    ] {
        let time = written.elapsed(now);
        assert_eq!(time.map(|time| time.as_secs()), elapsed, "{now:?}");
    }
}
