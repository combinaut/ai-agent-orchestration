//! Who may run, and when a lock or a name is free again.

use std::time::{Duration, SystemTime};

use super::{Entry, Occupant, PidField, Processes, SlotError, SlotName};

/// A lock without a readable holder is abandoned after this time.
pub(crate) const LOCK_MAX_AGE: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Admission {
    Run,
    RetryIn(Duration),
    GiveUp,
}

/// `pause` is the wanted time to the next try; the wait ends at `deadline`.
pub(crate) fn decide(
    used: usize,
    max: usize,
    now: SystemTime,
    deadline: SystemTime,
    pause: Duration,
) -> Admission {
    if used < max {
        return Admission::Run;
    }
    match deadline.duration_since(now) {
        Ok(left) if !left.is_zero() => Admission::RetryIn(pause.min(left)),
        _ => Admission::GiveUp,
    }
}

pub(crate) fn lock_is_abandoned(
    holder: &PidField,
    age: Duration,
    processes: &impl Processes,
) -> bool {
    match holder {
        PidField::Missing => age > LOCK_MAX_AGE,
        PidField::Invalid(_) => true,
        PidField::Valid(pid) => !processes.is_live(*pid),
    }
}

/// Returns whether a link must be removed before the name can be used.
pub(crate) fn claim(
    name: &SlotName,
    dir: &std::path::Path,
    occupant: Occupant,
    processes: &impl Processes,
) -> Result<bool, SlotError> {
    match occupant {
        Occupant::Nobody => Ok(false),
        Occupant::DanglingLink => Ok(true),
        Occupant::Slot(Entry::Readable { record, .. }) if record.is_live(processes) => {
            Err(SlotError::AlreadyLive {
                name: name.clone(),
                pid: record.text,
            })
        }
        Occupant::Slot(Entry::Readable {
            record,
            is_link: true,
        }) if record.has_valid_ids() => Ok(true),
        Occupant::Slot(_) | Occupant::Unknown => Err(SlotError::AlreadyExists {
            name: name.clone(),
            path: dir.join(name.as_ref()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::World;
    use super::*;

    #[test]
    fn free_place_runs_and_full_house_waits_until_the_deadline() {
        let at = |seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        let pause = Duration::from_secs(7);
        for (used, now, expected) in [
            (3, 0, Admission::Run),
            (3, 100, Admission::Run),
            (4, 0, Admission::RetryIn(pause)),
            (5, 0, Admission::RetryIn(pause)),
            (4, 98, Admission::RetryIn(Duration::from_secs(2))),
            (4, 100, Admission::GiveUp),
            (4, 101, Admission::GiveUp),
        ] {
            assert_eq!(decide(used, 4, at(now), at(100), pause), expected);
        }
    }

    #[test]
    fn lock_is_abandoned_without_a_live_holder() {
        let world = World::new();
        world.add_process(12);
        for (holder, age, expected) in [
            ("12", 1000, false),
            ("13", 0, true),
            ("rubbish", 0, true),
            ("", 30, false),
            ("", 31, true),
        ] {
            let age = Duration::from_secs(age);
            assert_eq!(lock_is_abandoned(&holder.into(), age, &world), expected);
        }
    }
}
