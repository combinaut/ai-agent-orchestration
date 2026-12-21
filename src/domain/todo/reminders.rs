/// Epoch deadline for a picker action or typed minutes or hours.
#[must_use]
pub fn remind_until(choice: &str, now: f64, tomorrow_nine: f64) -> Option<f64> {
    let seconds = match choice {
        "pick1" => 900,
        "pick2" => 3600,
        "pick3" => 7200,
        "pick4" => 14400,
        "pick5" => return Some(tomorrow_nine),
        _ => duration(choice.trim())?,
    };
    Some(now + f64::from(seconds))
}

fn duration(text: &str) -> Option<u32> {
    let (digits, unit) = text.split_at_checked(text.len().checked_sub(1)?)?;
    let factor = match unit {
        "m" | "M" => 60,
        "h" | "H" => 3600,
        _ => return None,
    };
    if digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let count = digits.parse::<u32>().ok()?;
    (count > 0).then_some(count * factor)
}

/// Action on one reminder file.
#[derive(Debug, PartialEq, Eq)]
pub enum Reminder {
    /// Leave a future or replaced reminder in place.
    Keep,
    /// Remove a malformed, orphaned or completed reminder.
    Remove,
    /// Open the companion question.
    Open,
    /// Move a failed attempt behind older reminders.
    Retry,
}

/// Snapshot of a reminder under the answers lock.
#[derive(PartialEq, Eq)]
pub struct Snapshot<'a> {
    /// Filesystem device number.
    pub device: u64,
    /// File identity on the device.
    pub inode: u64,
    /// Original epoch text including whitespace.
    pub text: &'a str,
}

impl Snapshot<'_> {
    /// Checks the companion and the elapsed seconds in this reopen pass.
    #[must_use]
    pub fn due(&self, companion: bool, now: f64, elapsed: f64) -> Reminder {
        let Ok(until) = self.text.trim().parse::<f64>() else {
            return Reminder::Remove;
        };
        if !companion {
            return Reminder::Remove;
        }
        if until <= now && elapsed < 20.0 {
            return Reminder::Open;
        }
        Reminder::Keep
    }

    /// Applies the opener status only to the original snapshot.
    #[must_use]
    pub fn opened(&self, current: Option<&Self>, code: Option<i32>) -> Reminder {
        if current != Some(self) {
            return Reminder::Keep;
        }
        if matches!(code, Some(0 | 73)) {
            Reminder::Remove
        } else {
            Reminder::Retry
        }
    }
}
