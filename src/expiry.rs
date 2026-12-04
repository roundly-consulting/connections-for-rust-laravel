//! How long a new connection lives by default (`CONNECTIONS_EXPIRY_DEFAULT`).

use std::fmt;
use std::str::FromStr;

use laravel::time::tz::TimeZone;
use laravel::time::{SignedDuration, Timestamp, civil};

/// A positive length of time: calendar months (years count as twelve) plus exact seconds
/// (weeks, days, hours, minutes and seconds).
///
/// Parsed from what the PHP twin accepts: a whole number of seconds (`3600`, at least 1), words
/// (`30 days`, `2 weeks`, `1 month 2 hours`) or ISO 8601 (`P30D`, `PT12H`). Months are added the
/// way PHP adds them: January 31 plus one month is March 3 (or 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Expiry {
    months: i64,
    seconds: i64,
}

/// A text that is no positive length of time.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` must be a positive interval such as \"30 days\" or a number of seconds")]
pub struct InvalidExpiry(pub String);

impl Expiry {
    /// `seconds` seconds, or `None` when it is not positive.
    #[must_use]
    pub const fn from_seconds(seconds: i64) -> Option<Self> {
        if seconds > 0 {
            Some(Self { months: 0, seconds })
        } else {
            None
        }
    }

    /// `months` calendar months, or `None` when it is not positive.
    #[must_use]
    pub const fn from_months(months: i64) -> Option<Self> {
        if months > 0 {
            Some(Self { months, seconds: 0 })
        } else {
            None
        }
    }

    /// Parses a positive length of time (`"30 days"`, `"PT1H"`, `"3600"`).
    ///
    /// # Errors
    ///
    /// When the text is no length of time, or isn't positive.
    pub fn parse(text: &str) -> Result<Self, InvalidExpiry> {
        let invalid = || InvalidExpiry(text.to_owned());
        let trimmed = text.trim();
        let unsigned = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
        if !unsigned.is_empty() && unsigned.bytes().all(|byte| byte.is_ascii_digit()) {
            let seconds: i64 = trimmed.parse().map_err(|_| invalid())?;
            return Self::from_seconds(seconds).ok_or_else(invalid);
        }
        let parsed = if trimmed.starts_with('P') {
            iso(trimmed)
        } else {
            words(trimmed)
        };
        parsed
            .filter(|expiry| expiry.months > 0 || expiry.seconds > 0)
            .ok_or_else(invalid)
    }

    /// `instant` plus this length of time. A sum past the latest instant the database layer
    /// can hold (the end of year 9999) is that instant: "practically never", never a panic and
    /// never an expiry in the past.
    #[must_use]
    pub fn add_to(&self, instant: Timestamp) -> Timestamp {
        self.checked_add_to(instant).unwrap_or_else(latest)
    }

    fn checked_add_to(&self, instant: Timestamp) -> Option<Timestamp> {
        let mut at = instant;
        if self.months != 0 {
            let date = instant.to_zoned_datetime(TimeZone::UTC).datetime();
            let total = (i64::from(date.year()) * 12 + i64::from(date.month()) - 1).checked_add(self.months)?;
            let year = i16::try_from(total.div_euclid(12)).ok()?;
            let month = i8::try_from(total.rem_euclid(12) + 1).ok()?;
            // PHP overflows: day 31 of a 30-day month is the 1st of the next.
            let first = civil::Date::new(year, month, 1)
                .ok()?
                .to_datetime(date.time())
                .to_zoned_datetime(TimeZone::UTC)
                .ok()?
                .timestamp();
            let days = i64::from(date.day()) - 1;
            at = first.checked_add(SignedDuration::from_secs(days * 86_400)).ok()?;
        }
        at.checked_add(SignedDuration::from_secs(self.seconds)).ok()
    }
}

/// The latest whole second of year 9999, the end of what jiff and every supported database
/// hold.
fn latest() -> Timestamp {
    civil::date(9999, 12, 31)
        .at(23, 59, 59, 0)
        .to_zoned_datetime(TimeZone::UTC)
        .map_or(Timestamp::MAX, |zoned| zoned.timestamp())
}

fn iso(text: &str) -> Option<Expiry> {
    let body = text.strip_prefix('P')?;
    if body.is_empty() || body == "T" {
        return None;
    }
    let (date, time) = body.split_once('T').unwrap_or((body, ""));
    let mut expiry = Expiry::default();
    for (amount, unit) in designators(date)? {
        match unit {
            'Y' => expiry.months = expiry.months.checked_add(amount.checked_mul(12)?)?,
            'M' => expiry.months = expiry.months.checked_add(amount)?,
            'W' => expiry.seconds = expiry.seconds.checked_add(amount.checked_mul(7 * 86_400)?)?,
            'D' => expiry.seconds = expiry.seconds.checked_add(amount.checked_mul(86_400)?)?,
            _ => return None,
        }
    }
    for (amount, unit) in designators(time)? {
        match unit {
            'H' => expiry.seconds = expiry.seconds.checked_add(amount.checked_mul(3_600)?)?,
            'M' => expiry.seconds = expiry.seconds.checked_add(amount.checked_mul(60)?)?,
            'S' => expiry.seconds = expiry.seconds.checked_add(amount)?,
            _ => return None,
        }
    }
    Some(expiry)
}

/// `30D2H` → `[(30, 'D'), (2, 'H')]`.
fn designators(text: &str) -> Option<Vec<(i64, char)>> {
    let mut parts = Vec::new();
    let mut digits = String::new();
    for character in text.chars() {
        if character.is_ascii_digit() {
            digits.push(character);
        } else {
            if digits.is_empty() {
                return None;
            }
            parts.push((digits.parse().ok()?, character));
            digits.clear();
        }
    }
    digits.is_empty().then_some(parts)
}

fn words(text: &str) -> Option<Expiry> {
    let mut expiry = Expiry::default();
    let mut tokens = text.split_whitespace().peekable();
    let mut any = false;
    while let Some(token) = tokens.next() {
        let digits: String = token.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return None;
        }
        let amount: i64 = digits.parse().ok()?;
        let unit = match &token[digits.len()..] {
            "" => tokens.next()?,
            unit => unit,
        };
        let unit = unit.to_ascii_lowercase();
        let (months, seconds) = match unit.as_str() {
            "year" | "years" | "y" | "yr" | "yrs" => (amount.checked_mul(12)?, 0),
            "month" | "months" | "mo" | "mos" => (amount, 0),
            "week" | "weeks" | "w" => (0, amount.checked_mul(7 * 86_400)?),
            "day" | "days" | "d" => (0, amount.checked_mul(86_400)?),
            "hour" | "hours" | "h" => (0, amount.checked_mul(3_600)?),
            "minute" | "minutes" | "min" | "mins" | "m" => (0, amount.checked_mul(60)?),
            "second" | "seconds" | "sec" | "secs" | "s" => (0, amount),
            _ => return None,
        };
        expiry.months = expiry.months.checked_add(months)?;
        expiry.seconds = expiry.seconds.checked_add(seconds)?;
        any = true;
    }
    any.then_some(expiry)
}

impl FromStr for Expiry {
    type Err = InvalidExpiry;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

impl fmt::Display for Expiry {
    /// `1 month 3600 seconds`, `30 days` style: months, then whole days, then seconds.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        let plural = |amount: i64, unit: &str| format!("{amount} {unit}{}", if amount == 1 { "" } else { "s" });
        if self.months != 0 {
            parts.push(plural(self.months, "month"));
        }
        let (days, seconds) = (self.seconds / 86_400, self.seconds % 86_400);
        if days != 0 {
            parts.push(plural(days, "day"));
        }
        if seconds != 0 {
            parts.push(plural(seconds, "second"));
        }
        formatter.write_str(&parts.join(" "))
    }
}

impl From<std::time::Duration> for Expiry {
    /// Whole seconds of `duration` (at least one).
    fn from(duration: std::time::Duration) -> Self {
        Self {
            months: 0,
            seconds: i64::try_from(duration.as_secs()).unwrap_or(i64::MAX).max(1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap_or(Timestamp::UNIX_EPOCH)
    }

    #[test]
    fn it_parses_what_php_accepts() {
        assert_eq!(
            Expiry::parse("30 days"),
            Ok(Expiry {
                months: 0,
                seconds: 30 * 86_400
            })
        );
        assert_eq!(
            Expiry::parse(" 3600 "),
            Ok(Expiry {
                months: 0,
                seconds: 3_600
            })
        );
        assert_eq!(
            Expiry::parse("2 weeks"),
            Ok(Expiry {
                months: 0,
                seconds: 14 * 86_400
            })
        );
        assert_eq!(
            Expiry::parse("1 month 2 hours"),
            Ok(Expiry {
                months: 1,
                seconds: 7_200
            })
        );
        assert_eq!(Expiry::parse("1y"), Ok(Expiry { months: 12, seconds: 0 }));
        assert_eq!(
            Expiry::parse("P1Y2M3W4DT5H6M7S"),
            Ok(Expiry {
                months: 14,
                seconds: 25 * 86_400 + 5 * 3_600 + 6 * 60 + 7,
            })
        );
        for bad in [
            "0",
            "-5",
            "soon",
            "0 days",
            "P",
            "PT",
            "P1X",
            "PT1D",
            "1 fortnight",
            "days",
            "P1",
        ] {
            assert!(Expiry::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn it_adds_like_php() {
        let month = Expiry::from_months(1).unwrap_or_default();
        assert_eq!(month.add_to(at("2026-01-31T10:00:00Z")), at("2026-03-03T10:00:00Z"));
        let day = Expiry::from_seconds(86_400).unwrap_or_default();
        assert_eq!(day.add_to(at("2026-01-31T10:00:00Z")), at("2026-02-01T10:00:00Z"));
        assert_eq!(Expiry::from(std::time::Duration::from_millis(5)).seconds, 1);
    }

    #[test]
    fn it_describes_itself() {
        assert_eq!(
            Expiry::parse("1 month 1 day 5 seconds").map(|e| e.to_string()),
            Ok("1 month 1 day 5 seconds".into())
        );
        assert_eq!(Expiry::parse("2 days").map(|e| e.to_string()), Ok("2 days".into()));
    }
}
