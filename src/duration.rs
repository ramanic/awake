use chrono::{DateTime, Duration, Local, NaiveTime, TimeZone};

const MAX: Duration = Duration::days(7);
const TOO_LONG: &str = "The longest timer is 7 days. Use \"Stay awake\" for longer.";

/// Parses what the user typed into the custom dialog and returns the deadline.
///
/// Accepts plain minutes ("90"), hours and minutes ("1h30m", "2h", "45m"),
/// or a 24-hour clock time ("18:30"), which means the next time the clock shows it.
pub fn parse_deadline(input: &str, now: DateTime<Local>) -> Result<DateTime<Local>, String> {
    let s: String = input.trim().to_lowercase().split_whitespace().collect();
    if s.is_empty() {
        return Err("Enter a duration such as 90, 1h30m or 18:30.".into());
    }

    let deadline = if s.contains(':') {
        let time = NaiveTime::parse_from_str(&s, "%H:%M")
            .map_err(|_| format!("\"{input}\" is not a 24-hour time such as 18:30."))?;
        next_occurrence(time, now)?
    } else {
        let span = parse_span(&s).ok_or_else(|| {
            format!("\"{input}\" is not a duration. Use minutes (90), 1h30m or 18:30.")
        })?;
        // Checked before adding, so a huge number cannot overflow the date.
        if span > MAX {
            return Err(TOO_LONG.into());
        }
        now + span
    };

    let span = deadline - now;
    if span <= Duration::zero() {
        return Err("The duration must be longer than zero.".into());
    }
    if span > MAX {
        return Err(TOO_LONG.into());
    }
    Ok(deadline)
}

fn parse_span(s: &str) -> Option<Duration> {
    if s.chars().all(|c| c.is_ascii_digit()) {
        return Duration::try_minutes(s.parse().ok()?);
    }

    let mut total = Duration::zero();
    let mut number = String::new();
    let mut seen_unit = false;
    for c in s.chars() {
        if c.is_ascii_digit() {
            number.push(c);
            continue;
        }
        let n: i64 = number.parse().ok()?;
        number.clear();
        let part = match c {
            'h' => Duration::try_hours(n)?,
            'm' => Duration::try_minutes(n)?,
            _ => return None,
        };
        total = total.checked_add(&part)?;
        seen_unit = true;
    }
    (number.is_empty() && seen_unit).then_some(total)
}

fn next_occurrence(time: NaiveTime, now: DateTime<Local>) -> Result<DateTime<Local>, String> {
    // Today first, then tomorrow. When clocks go back the time happens twice, and either
    // occurrence may already have passed, so take the first one still ahead.
    (0..=1)
        .map(|days| now.date_naive().and_time(time) + Duration::days(days))
        .flat_map(|naive| {
            let local = Local.from_local_datetime(&naive);
            [local.earliest(), local.latest()]
        })
        .flatten()
        .find(|t| *t > now)
        .ok_or_else(|| "That time does not exist because of a clock change.".into())
}

/// Remaining time in whole minutes, rounded up so "0m" never shows while time is left.
fn minutes_left(remaining: Duration) -> i64 {
    (remaining.num_seconds().max(0) + 59) / 60
}

/// Short form for the menu bar title: "1:05" for an hour or more, then "23m", then "45s".
pub fn short(remaining: Duration) -> String {
    let secs = remaining.num_seconds().max(0);
    let mins = minutes_left(remaining);
    if secs < 60 {
        format!("{secs}s")
    } else if mins >= 60 {
        format!("{}:{:02}", mins / 60, mins % 60)
    } else {
        format!("{mins}m")
    }
}

/// Long form for the status line in the menu: "1h 5m left".
pub fn long(remaining: Duration) -> String {
    let mins = minutes_left(remaining);
    match (mins / 60, mins % 60) {
        (0, 0) => "less than a minute left".into(),
        (0, m) => format!("{m}m left"),
        (h, 0) => format!("{h}h left"),
        (h, m) => format!("{h}h {m}m left"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 6, 10, 14, 0, 0).unwrap()
    }

    #[test]
    fn plain_minutes() {
        assert_eq!(
            parse_deadline("90", now()).unwrap() - now(),
            Duration::minutes(90)
        );
    }

    #[test]
    fn hours_and_minutes() {
        assert_eq!(
            parse_deadline("1h30m", now()).unwrap() - now(),
            Duration::minutes(90)
        );
        assert_eq!(
            parse_deadline(" 2H ", now()).unwrap() - now(),
            Duration::hours(2)
        );
        assert_eq!(
            parse_deadline("45m", now()).unwrap() - now(),
            Duration::minutes(45)
        );
    }

    #[test]
    fn clock_time_later_today() {
        let d = parse_deadline("18:30", now()).unwrap();
        assert_eq!(d - now(), Duration::minutes(4 * 60 + 30));
    }

    #[test]
    fn clock_time_already_passed_means_tomorrow() {
        let d = parse_deadline("09:00", now()).unwrap();
        assert_eq!(d - now(), Duration::hours(19));
    }

    #[test]
    fn rejects_bad_input() {
        for bad in [
            "",
            "abc",
            "1x",
            "h",
            "0",
            "25:00",
            "1h30",
            "8d",
            "200000000000000",
            "100000000000h",
            "99999999999999999999",
        ] {
            assert!(parse_deadline(bad, now()).is_err(), "{bad:?} should fail");
        }
    }

    #[test]
    fn rejects_more_than_a_week() {
        assert!(parse_deadline("169h", now()).is_err());
        assert!(parse_deadline("168h", now()).is_ok());
    }

    #[test]
    fn short_format() {
        assert_eq!(short(Duration::seconds(3 * 3600 + 5 * 60)), "3:05");
        assert_eq!(short(Duration::seconds(3 * 3600 + 4 * 60 + 1)), "3:05");
        assert_eq!(short(Duration::seconds(22 * 60 + 1)), "23m");
        assert_eq!(short(Duration::seconds(45)), "45s");
        assert_eq!(short(Duration::seconds(2 * 3600 - 1)), "2:00");
        assert_eq!(short(Duration::seconds(3600 - 1)), "1:00");
    }

    #[test]
    fn long_format() {
        assert_eq!(long(Duration::seconds(3600 + 5 * 60)), "1h 5m left");
        assert_eq!(long(Duration::seconds(7200)), "2h left");
        assert_eq!(long(Duration::seconds(30)), "1m left");
        assert_eq!(long(Duration::seconds(2 * 3600 - 1)), "2h left");
        assert_eq!(long(Duration::zero()), "less than a minute left");
    }
}
