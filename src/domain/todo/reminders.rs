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
