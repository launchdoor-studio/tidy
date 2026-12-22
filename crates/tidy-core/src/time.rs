//! Wall-clock parsing and timezone conversion. Events keep a local time plus an
//! IANA zone; instants are always derived, so DST changes never move an event.
use crate::error::{invalid, Error, Result};
use chrono::{
    DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, Offset,
    SecondsFormat, TimeZone, Utc, Weekday,
};
pub use chrono_tz::Tz;

pub fn system_tz() -> String {
    iana_time_zone::get_timezone()
        .ok()
        .filter(|t| t.parse::<Tz>().is_ok())
        .unwrap_or_else(|| "UTC".into())
}

pub fn parse_tz(s: &str) -> Result<Tz> {
    s.trim()
        .parse::<Tz>()
        .map_err(|_| Error::Invalid(format!("Unknown timezone \"{s}\". Use a name like Asia/Kolkata.")))
}

/// Local → instant. Skipped times move forward by the gap; repeated times use the first.
pub fn to_utc(local: NaiveDateTime, tz: Tz) -> DateTime<Utc> {
    match tz.from_local_datetime(&local) {
        LocalResult::Single(t) => t.with_timezone(&Utc),
        LocalResult::Ambiguous(a, _) => a.with_timezone(&Utc),
        LocalResult::None => {
            let before = tz.offset_from_utc_datetime(&(local - Duration::hours(24))).fix();
            Utc.from_utc_datetime(&(local - Duration::seconds(before.local_minus_utc() as i64)))
        }
    }
}

pub fn to_local(at: DateTime<Utc>, tz: Tz) -> NaiveDateTime {
    at.with_timezone(&tz).naive_local()
}

pub fn stamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn parse_stamp(s: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|_| Error::Invalid(format!("Not a valid timestamp: \"{s}\"")))
}

pub const LOCAL_FMT: &str = "%Y-%m-%dT%H:%M:%S";

pub fn fmt_local(t: NaiveDateTime) -> String {
    t.format(LOCAL_FMT).to_string()
}

pub fn parse_local(s: &str) -> Result<NaiveDateTime> {
    for f in [LOCAL_FMT, "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(t) = NaiveDateTime::parse_from_str(s, f) {
            return Ok(t);
        }
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Ok(d.and_time(NaiveTime::MIN));
    }
    invalid(format!("Not a valid date and time: \"{s}\""))
}

/// Seconds from "90s", "10m", "1h30m", "2d", "1w". A bare "0" is allowed.
pub fn parse_duration(s: &str) -> Result<i64> {
    let t = s.trim().to_lowercase().replace(' ', "");
    let bad = || Error::Invalid(format!("Not a valid duration: \"{s}\". Use 30s, 10m, 1h30m or 2d."));
    if t == "0" {
        return Ok(0);
    }
    let (mut total, mut num, mut unit) = (0i64, String::new(), String::new());
    let mut parts = vec![];
    for c in t.chars() {
        if c.is_ascii_digit() {
            if !unit.is_empty() {
                parts.push((std::mem::take(&mut num), std::mem::take(&mut unit)));
            }
            num.push(c);
        } else {
            unit.push(c);
        }
    }
    parts.push((num, unit));
    for (n, u) in parts {
        let n: i64 = n.parse().map_err(|_| bad())?;
        let mult = match u.as_str() {
            "s" | "sec" | "secs" | "second" | "seconds" => 1,
            "m" | "min" | "mins" | "minute" | "minutes" => 60,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
            "d" | "day" | "days" => 86400,
            "w" | "week" | "weeks" => 604800,
            _ => return Err(bad()),
        };
        total = n.checked_mul(mult).and_then(|v| total.checked_add(v)).ok_or_else(bad)?;
    }
    if total > 86400 * 3660 {
        return Err(bad());
    }
    Ok(total)
}

pub fn parse_weekday(s: &str) -> Option<Weekday> {
    Some(match s {
        "mon" | "monday" => Weekday::Mon,
        "tue" | "tues" | "tuesday" => Weekday::Tue,
        "wed" | "wednesday" => Weekday::Wed,
        "thu" | "thur" | "thurs" | "thursday" => Weekday::Thu,
        "fri" | "friday" => Weekday::Fri,
        "sat" | "saturday" => Weekday::Sat,
        "sun" | "sunday" => Weekday::Sun,
        _ => return None,
    })
}

fn parse_clock(s: &str) -> Option<NaiveTime> {
    let s = s.trim();
    for f in ["%H:%M", "%H:%M:%S"] {
        if let Ok(t) = NaiveTime::parse_from_str(s, f) {
            return Some(t);
        }
    }
    let (body, pm) = if let Some(b) = s.strip_suffix("pm") {
        (b.trim(), true)
    } else if let Some(b) = s.strip_suffix("am") {
        (b.trim(), false)
    } else {
        return None;
    };
    let (h, m) = body.split_once(':').unwrap_or((body, "0"));
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    if !(1..=12).contains(&h) {
        return None;
    }
    NaiveTime::from_hms_opt(h % 12 + if pm { 12 } else { 0 }, m, 0)
}

/// Parses ISO dates, "today 18:00", "tomorrow 9am", "fri 18:00", "18:00", "in 2h", "now".
pub fn parse_when(input: &str, tz: Tz, now: DateTime<Utc>) -> Result<NaiveDateTime> {
    let raw = input.trim();
    if let Ok(t) = DateTime::parse_from_rfc3339(raw) {
        return Ok(to_local(t.with_timezone(&Utc), tz));
    }
    for f in ["%Y-%m-%dT%H:%M%:z", "%Y-%m-%d %H:%M%:z", "%Y-%m-%d %H:%M:%S%:z"] {
        if let Ok(t) = DateTime::parse_from_str(raw, f) {
            return Ok(to_local(t.with_timezone(&Utc), tz));
        }
    }
    if let Ok(t) = parse_local(raw) {
        return Ok(t);
    }
    let s = raw.to_lowercase();
    let here = to_local(now, tz);
    if s == "now" {
        return Ok(here);
    }
    if let Some(rest) = s.strip_prefix("in ") {
        return Ok(to_local(now + Duration::seconds(parse_duration(rest)?), tz));
    }
    if let Some(t) = parse_clock(&s) {
        let today = here.date().and_time(t);
        return Ok(if today > here { today } else { today + Duration::days(1) });
    }
    let (day, clock) = s.split_once(' ').unwrap_or((&s, ""));
    let day = day.trim_end_matches(',');
    let clock = clock.trim().trim_start_matches("at ");
    let date = match day {
        "today" => Some(here.date()),
        "tomorrow" => Some(here.date() + Duration::days(1)),
        _ => parse_weekday(day).map(|w| {
            let ahead = (w.num_days_from_monday() as i64
                - here.weekday().num_days_from_monday() as i64)
                .rem_euclid(7);
            here.date() + Duration::days(ahead)
        }).or_else(|| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()),
    };
    if let Some(date) = date {
        if clock.is_empty() {
            return Ok(date.and_time(NaiveTime::MIN));
        }
        if let Some(t) = parse_clock(clock) {
            let at = date.and_time(t);
            // "fri 9am" said on Friday afternoon means next Friday.
            let wrapped = parse_weekday(day).is_some() && at <= here;
            return Ok(if wrapped { at + Duration::days(7) } else { at });
        }
    }
    invalid(format!(
        "Couldn't read the time \"{input}\". Try \"2026-12-24 18:00\", \"tomorrow 9am\", \"fri 18:00\" or \"in 2h\"."
    ))
}
