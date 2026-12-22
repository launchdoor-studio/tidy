//! The RRULE subset Tidy supports. Rules are evaluated over naive datetimes: local
//! time for daily and longer, UTC for hourly and minutely, so an hourly job keeps
//! running every hour through a DST change.
use crate::error::{invalid, Error, Result};
use crate::time::{parse_duration, parse_stamp, parse_weekday, to_local};
use chrono::{DateTime, Datelike, Duration, Months, NaiveDate, NaiveDateTime, NaiveTime, Utc, Weekday};
use chrono_tz::Tz;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freq {
    Minutely,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Until {
    Local(NaiveDateTime),
    Utc(DateTime<Utc>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub freq: Freq,
    pub interval: i64,
    pub count: Option<u32>,
    pub until: Option<Until>,
    pub by_day: Vec<(i32, Weekday)>,
    pub by_month_day: Vec<i32>,
    pub by_month: Vec<u32>,
    pub by_set_pos: Vec<i32>,
}

const DAYS: [(&str, Weekday); 7] = [
    ("MO", Weekday::Mon), ("TU", Weekday::Tue), ("WE", Weekday::Wed), ("TH", Weekday::Thu),
    ("FR", Weekday::Fri), ("SA", Weekday::Sat), ("SU", Weekday::Sun),
];

fn day_code(d: Weekday) -> &'static str {
    DAYS[d.num_days_from_monday() as usize].0
}

/// Turns "daily", "weekdays", "every 2h", "mon,thu" or an RRULE into a canonical RRULE.
pub fn normalize(input: &str) -> Result<String> {
    let s = input.trim();
    if s.to_uppercase().contains("FREQ=") {
        return Ok(Rule::parse(s)?.to_string());
    }
    let l = s.to_lowercase();
    let simple = match l.as_str() {
        "hourly" => Some("FREQ=HOURLY".to_string()),
        "daily" => Some("FREQ=DAILY".into()),
        "weekdays" => Some("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR".into()),
        "weekends" => Some("FREQ=WEEKLY;BYDAY=SA,SU".into()),
        "weekly" => Some("FREQ=WEEKLY".into()),
        "monthly" => Some("FREQ=MONTHLY".into()),
        "yearly" => Some("FREQ=YEARLY".into()),
        _ => None,
    };
    if let Some(r) = simple {
        return Ok(Rule::parse(&r)?.to_string());
    }
    if let Some(rest) = l.strip_prefix("every ") {
        let secs = parse_duration(rest)?;
        let (freq, n) = match secs {
            0 => return invalid("A repeat interval must be at least one minute."),
            s if s % 604800 == 0 => ("WEEKLY", s / 604800),
            s if s % 86400 == 0 => ("DAILY", s / 86400),
            s if s % 3600 == 0 => ("HOURLY", s / 3600),
            s if s % 60 == 0 => ("MINUTELY", s / 60),
            _ => return invalid("A repeat interval must be a whole number of minutes."),
        };
        return Ok(Rule::parse(&format!("FREQ={freq};INTERVAL={n}"))?.to_string());
    }
    let days: Option<Vec<_>> = l.split(',').map(|d| parse_weekday(d.trim())).collect();
    if let Some(days) = days {
        let codes: Vec<_> = days.into_iter().map(day_code).collect();
        return Ok(Rule::parse(&format!("FREQ=WEEKLY;BYDAY={}", codes.join(",")))?.to_string());
    }
    invalid(format!(
        "Couldn't read the repeat \"{input}\". Try daily, weekdays, weekly, monthly, \"every 2h\", \"mon,thu\" or an RRULE."
    ))
}

impl Rule {
    pub fn parse(s: &str) -> Result<Rule> {
        let s = s.trim().to_uppercase();
        let s = s.strip_prefix("RRULE:").unwrap_or(&s);
        let mut r = Rule {
            freq: Freq::Daily, interval: 1, count: None, until: None,
            by_day: vec![], by_month_day: vec![], by_month: vec![], by_set_pos: vec![],
        };
        let mut has_freq = false;
        let ints = |k: &str, v: &str, lo: i32, hi: i32| -> Result<Vec<i32>> {
            v.split(',').map(|x| {
                x.parse::<i32>().ok().filter(|n| *n != 0 && (lo..=hi).contains(n))
                    .ok_or_else(|| Error::Invalid(format!("Invalid {k} value \"{x}\" in the repeat rule.")))
            }).collect()
        };
        for part in s.split(';').filter(|p| !p.is_empty()) {
            let (k, v) = part.split_once('=')
                .ok_or_else(|| Error::Invalid(format!("Invalid repeat rule part \"{part}\".")))?;
            match k {
                "FREQ" => {
                    has_freq = true;
                    r.freq = match v {
                        "MINUTELY" => Freq::Minutely, "HOURLY" => Freq::Hourly, "DAILY" => Freq::Daily,
                        "WEEKLY" => Freq::Weekly, "MONTHLY" => Freq::Monthly, "YEARLY" => Freq::Yearly,
                        _ => return invalid(format!("Repeat frequency {v} isn't supported.")),
                    }
                }
                "INTERVAL" => r.interval = v.parse().ok().filter(|n| (1..=100_000).contains(n))
                    .ok_or_else(|| Error::Invalid(format!("Invalid repeat interval \"{v}\".")))?,
                "COUNT" => r.count = Some(v.parse().ok().filter(|n| (1..=1_000_000).contains(n))
                    .ok_or_else(|| Error::Invalid(format!("Invalid repeat count \"{v}\".")))?),
                "UNTIL" => r.until = Some(parse_until(v)?),
                "BYDAY" => for d in v.split(',') {
                    let bad = || Error::Invalid(format!("Invalid weekday \"{d}\" in the repeat rule."));
                    if !d.is_ascii() || d.len() < 2 { return Err(bad()); }
                    let (n, code) = d.split_at(d.len() - 2);
                    let day = DAYS.iter().find(|x| x.0 == code).ok_or_else(bad)?.1;
                    let n = if n.is_empty() { 0 } else {
                        n.parse::<i32>().ok().filter(|n| *n != 0 && n.abs() <= 5).ok_or_else(bad)?
                    };
                    r.by_day.push((n, day));
                },
                "BYMONTHDAY" => r.by_month_day = ints(k, v, -31, 31)?,
                "BYMONTH" => r.by_month = ints(k, v, 1, 12)?.into_iter().map(|n| n as u32).collect(),
                "BYSETPOS" => r.by_set_pos = ints(k, v, -31, 31)?,
                "WKST" if v == "MO" => {}
                _ => return invalid(format!("Repeat rule part {k}={v} isn't supported.")),
            }
        }
        if !has_freq { return invalid("A repeat rule needs FREQ."); }
        if r.count.is_some() && r.until.is_some() {
            return invalid("Use either an end date or a number of repeats, not both.");
        }
        if r.is_subdaily() && !(r.by_day.is_empty() && r.by_month_day.is_empty() && r.by_month.is_empty() && r.by_set_pos.is_empty()) {
            return invalid("Hourly and minutely repeats can't be limited to certain days.");
        }
        if r.by_day.iter().any(|d| d.0 != 0) && r.freq != Freq::Monthly {
            return invalid("Numbered weekdays like 2MO only work with monthly repeats.");
        }
        let monthly_only = !r.by_month_day.is_empty() || !r.by_set_pos.is_empty();
        if monthly_only && r.freq != Freq::Monthly {
            return invalid("BYMONTHDAY and BYSETPOS only work with monthly repeats.");
        }
        if r.freq == Freq::Yearly && !r.by_day.is_empty() {
            return invalid("Yearly repeats can't be limited to weekdays.");
        }
        if !r.by_month_day.is_empty() && !r.by_day.is_empty() {
            return invalid("Use either days of the month or weekdays, not both.");
        }
        Ok(r)
    }

    pub fn is_subdaily(&self) -> bool {
        matches!(self.freq, Freq::Minutely | Freq::Hourly)
    }

    /// Moves day-bound parts when a whole series is dragged to another day.
    pub fn shift_days(&mut self, days: i64) -> Result<()> {
        if days == 0 || self.is_subdaily() { return Ok(()); }
        match self.freq {
            Freq::Weekly | Freq::Daily => for d in &mut self.by_day {
                d.1 = DAYS[(d.1.num_days_from_monday() as i64 + days).rem_euclid(7) as usize].1;
            },
            _ if !(self.by_day.is_empty() && self.by_month_day.is_empty() && self.by_month.is_empty()) => {
                return invalid("This repeat is tied to certain days of the month. Edit the repeat instead of moving it.");
            }
            _ => {}
        }
        Ok(())
    }

    /// The rule's end as a naive time in the space the rule is evaluated in.
    fn until_naive(&self, tz: Tz) -> Option<NaiveDateTime> {
        Some(match (self.until.as_ref()?, self.is_subdaily()) {
            (Until::Local(t), false) => *t,
            (Until::Local(t), true) => crate::time::to_utc(*t, tz).naive_utc(),
            (Until::Utc(t), false) => to_local(*t, tz),
            (Until::Utc(t), true) => t.naive_utc(),
        })
    }

    fn period_start(&self, start: NaiveDateTime, n: i64) -> Option<NaiveDateTime> {
        let k = n.checked_mul(self.interval)?;
        let d = start.date();
        let day = |d: NaiveDate| d.and_time(NaiveTime::MIN);
        match self.freq {
            Freq::Minutely => start.checked_add_signed(Duration::try_minutes(k)?),
            Freq::Hourly => start.checked_add_signed(Duration::try_hours(k)?),
            Freq::Daily => d.checked_add_signed(Duration::try_days(k)?).map(day),
            Freq::Weekly => {
                let monday = d - Duration::days(d.weekday().num_days_from_monday() as i64);
                monday.checked_add_signed(Duration::try_weeks(k)?).map(day)
            }
            Freq::Monthly => d.with_day(1)?.checked_add_months(Months::new(k.try_into().ok()?)).map(day),
            Freq::Yearly => NaiveDate::from_ymd_opt(d.year().checked_add(k.try_into().ok()?)?, 1, 1).map(day),
        }
    }

    fn candidates(&self, start: NaiveDateTime, p: NaiveDateTime) -> Vec<NaiveDateTime> {
        let t = start.time();
        let d = p.date();
        let month_ok = |d: NaiveDate| self.by_month.is_empty() || self.by_month.contains(&d.month());
        match self.freq {
            Freq::Minutely | Freq::Hourly => vec![p],
            Freq::Daily => {
                let ok = month_ok(d) && (self.by_day.is_empty() || self.by_day.iter().any(|x| x.1 == d.weekday()));
                if ok { vec![d.and_time(t)] } else { vec![] }
            }
            Freq::Weekly => {
                let mut days: Vec<i64> = if self.by_day.is_empty() {
                    vec![start.weekday().num_days_from_monday() as i64]
                } else {
                    self.by_day.iter().map(|x| x.1.num_days_from_monday() as i64).collect()
                };
                days.sort();
                days.dedup();
                days.into_iter().map(|n| d + Duration::days(n)).filter(|d| month_ok(*d)).map(|d| d.and_time(t)).collect()
            }
            Freq::Monthly => {
                if !month_ok(d) { return vec![]; }
                let len = (d + Months::new(1)).signed_duration_since(d).num_days() as i32;
                let mut days: Vec<i32> = vec![];
                if !self.by_day.is_empty() {
                    for (n, wd) in &self.by_day {
                        let all: Vec<i32> = (1..=len)
                            .filter(|x| d.with_day(*x as u32).unwrap().weekday() == *wd).collect();
                        match *n {
                            0 => days.extend(all),
                            n if n > 0 => days.extend(all.get(n as usize - 1)),
                            n => days.extend(all.len().checked_sub(n.unsigned_abs() as usize).map(|i| all[i])),
                        }
                    }
                } else if !self.by_month_day.is_empty() {
                    days.extend(self.by_month_day.iter().map(|n| if *n < 0 { len + 1 + n } else { *n }));
                } else {
                    days.push(start.day() as i32);
                }
                days.retain(|x| (1..=len).contains(x));
                days.sort();
                days.dedup();
                if !self.by_set_pos.is_empty() {
                    let n = days.len() as i32;
                    let mut idx: Vec<i32> = self.by_set_pos.iter()
                        .map(|p| if *p > 0 { p - 1 } else { n + p }).filter(|i| (0..n).contains(i)).collect();
                    idx.sort();
                    idx.dedup();
                    days = idx.into_iter().map(|i| days[i as usize]).collect();
                }
                days.into_iter().map(|x| d.with_day(x as u32).unwrap().and_time(t)).collect()
            }
            Freq::Yearly => {
                let months = if self.by_month.is_empty() { vec![start.month()] } else {
                    let mut m = self.by_month.clone();
                    m.sort();
                    m.dedup();
                    m
                };
                months.into_iter().filter_map(|m| NaiveDate::from_ymd_opt(d.year(), m, start.day()))
                    .map(|d| d.and_time(t)).collect()
            }
        }
    }

    /// Occurrences in `[from, to)`, at most `limit`.
    pub fn between(&self, start: NaiveDateTime, tz: Tz, from: NaiveDateTime, to: NaiveDateTime, limit: usize) -> Vec<NaiveDateTime> {
        let until = self.until_naive(tz);
        // Without COUNT, jump straight to the window instead of walking from the start.
        let mut n = if self.count.is_some() || from <= start { 0 } else {
            let gap = from - start;
            let periods = match self.freq {
                Freq::Minutely => gap.num_minutes(),
                Freq::Hourly => gap.num_hours(),
                Freq::Daily => gap.num_days(),
                Freq::Weekly => gap.num_weeks(),
                Freq::Monthly => (from.year() - start.year()) as i64 * 12 + from.month() as i64 - start.month() as i64,
                Freq::Yearly => (from.year() - start.year()) as i64,
            };
            (periods / self.interval - 1).max(0)
        };
        let (mut out, mut seen) = (vec![], 0u32);
        while let Some(p) = self.period_start(start, n) {
            if p >= to || out.len() >= limit { break; }
            for c in self.candidates(start, p) {
                if c < start { continue; }
                if until.is_some_and(|u| c > u) { return out; }
                seen += 1;
                if self.count.is_some_and(|m| seen > m) || c >= to || out.len() >= limit { return out; }
                if c >= from { out.push(c); }
            }
            n += 1;
        }
        out
    }
}

fn parse_until(v: &str) -> Result<Until> {
    let bad = || Error::Invalid(format!("Invalid repeat end \"{v}\". Use a date like 20261231."));
    if let Ok(d) = NaiveDate::parse_from_str(&v.replace('-', ""), "%Y%m%d") {
        return Ok(Until::Local(d.and_hms_opt(23, 59, 59).unwrap()));
    }
    if let Some(b) = v.strip_suffix('Z') {
        if let Ok(t) = NaiveDateTime::parse_from_str(b, "%Y%m%dT%H%M%S") {
            return Ok(Until::Utc(t.and_utc()));
        }
        return parse_stamp(v).map(Until::Utc).map_err(|_| bad());
    }
    NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").map(Until::Local).map_err(|_| bad())
}

impl std::fmt::Display for Rule {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let freq = match self.freq {
            Freq::Minutely => "MINUTELY", Freq::Hourly => "HOURLY", Freq::Daily => "DAILY",
            Freq::Weekly => "WEEKLY", Freq::Monthly => "MONTHLY", Freq::Yearly => "YEARLY",
        };
        write!(f, "FREQ={freq}")?;
        if self.interval != 1 { write!(f, ";INTERVAL={}", self.interval)?; }
        let join = |v: Vec<String>| v.join(",");
        if !self.by_month.is_empty() {
            write!(f, ";BYMONTH={}", join(self.by_month.iter().map(|x| x.to_string()).collect()))?;
        }
        if !self.by_month_day.is_empty() {
            write!(f, ";BYMONTHDAY={}", join(self.by_month_day.iter().map(|x| x.to_string()).collect()))?;
        }
        if !self.by_day.is_empty() {
            write!(f, ";BYDAY={}", join(self.by_day.iter().map(|(n, d)| {
                if *n == 0 { day_code(*d).to_string() } else { format!("{n}{}", day_code(*d)) }
            }).collect()))?;
        }
        if !self.by_set_pos.is_empty() {
            write!(f, ";BYSETPOS={}", join(self.by_set_pos.iter().map(|x| x.to_string()).collect()))?;
        }
        if let Some(c) = self.count { write!(f, ";COUNT={c}")?; }
        match &self.until {
            Some(Until::Local(t)) => write!(f, ";UNTIL={}", t.format("%Y%m%dT%H%M%S"))?,
            Some(Until::Utc(t)) => write!(f, ";UNTIL={}", t.format("%Y%m%dT%H%M%SZ"))?,
            None => {}
        }
        Ok(())
    }
}
