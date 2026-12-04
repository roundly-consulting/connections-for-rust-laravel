//! The package clock: UTC, whole seconds (the PHP twin's `datetime` precision), honouring test
//! time travel.

use laravel::time::{SignedDuration, Timestamp};

/// Now, truncated to the second.
#[must_use]
pub fn now() -> Timestamp {
    second(laravel::now().timestamp())
}

/// `instant` truncated to the whole second.
#[must_use]
pub fn second(instant: Timestamp) -> Timestamp {
    Timestamp::from_second(instant.as_second()).unwrap_or(instant)
}

/// `instant` plus `days` days.
#[must_use]
pub fn add_days(instant: Timestamp, days: u32) -> Timestamp {
    instant
        .checked_add(SignedDuration::from_secs(i64::from(days) * 86_400))
        .unwrap_or(instant)
}

/// `days` days before now.
#[must_use]
pub fn days_ago(days: u32) -> Timestamp {
    let now = now();
    now.checked_sub(SignedDuration::from_secs(i64::from(days) * 86_400))
        .unwrap_or(now)
}

/// Whole days from now until `instant`, rounded up (negative once past), as the PHP command's
/// `ceil(diffInDays)`.
#[must_use]
pub fn days_until(instant: Timestamp) -> i64 {
    let seconds = instant.as_second() - now().as_second();
    seconds.div_euclid(86_400) + i64::from(seconds.rem_euclid(86_400) != 0)
}
