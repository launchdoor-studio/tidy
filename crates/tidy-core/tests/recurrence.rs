use chrono::{DateTime, NaiveDateTime, Utc};
use tidy_core::recur::{normalize, Rule};
use tidy_core::time::*;

fn dt(s: &str) -> NaiveDateTime { parse_local(s).unwrap() }

/// Every supported shape of rule must agree with the reference RFC 5545 implementation.
#[test]
fn matches_reference_implementation() {
    let starts = ["2024-01-31T09:30:00", "2024-02-29T18:00:00", "2025-03-05T00:00:00", "2025-12-30T23:45:00"];
    let rules = [
        "FREQ=DAILY", "FREQ=DAILY;INTERVAL=3", "FREQ=DAILY;COUNT=20", "FREQ=DAILY;BYDAY=MO,FR", "FREQ=DAILY;UNTIL=20260801T000000Z",
        "FREQ=WEEKLY", "FREQ=WEEKLY;BYDAY=MO,WE,SU", "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SA", "FREQ=WEEKLY;INTERVAL=3;BYDAY=MO,FR;COUNT=17",
        "FREQ=MONTHLY", "FREQ=MONTHLY;INTERVAL=5", "FREQ=MONTHLY;BYMONTHDAY=1,15,-1", "FREQ=MONTHLY;BYDAY=2TU", "FREQ=MONTHLY;BYDAY=-1FR,1MO",
        "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", "FREQ=MONTHLY;BYMONTHDAY=31;COUNT=9", "FREQ=YEARLY", "FREQ=YEARLY;BYMONTH=2,8", "FREQ=YEARLY;INTERVAL=2",
        "FREQ=HOURLY;INTERVAL=7", "FREQ=HOURLY;INTERVAL=5;COUNT=300", "FREQ=MINUTELY;INTERVAL=45",
    ];
    let windows = [("2024-01-01T00:00:00", "2025-01-10T00:00:00"), ("2026-02-10T09:30:00", "2026-04-20T18:00:00"), ("2027-06-01T00:00:00", "2028-03-01T00:00:00")];
    let mut compared = 0;
    for s in starts {
        for r in rules {
            let set: rrule::RRuleSet = format!("DTSTART:{}Z\nRRULE:{r}", dt(s).format("%Y%m%dT%H%M%S")).parse().unwrap();
            for (a, b) in windows {
                let (from, to) = (dt(a), dt(b));
                let utc = |t: NaiveDateTime| t.and_utc().with_timezone(&rrule::Tz::UTC);
                // The reference's bounds are inclusive; ours is half-open.
                let want: Vec<_> = set.clone().after(utc(from)).before(utc(to)).all(20000).dates.iter().map(|d| d.naive_utc()).filter(|t| *t >= from && *t < to).collect();
                let got = Rule::parse(r).unwrap().between(dt(s), chrono_tz::UTC, from, to, usize::MAX);
                assert_eq!(got, want, "{r} from {s} in {a}..{b}");
                compared += want.len();
            }
        }
    }
    assert!(compared > 5000, "only compared {compared}");
}

#[test]
fn friendly_repeats() {
    for (a, b) in [("daily", "FREQ=DAILY"), ("weekdays", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR"), ("every 2 weeks", "FREQ=WEEKLY;INTERVAL=2"),
        ("every 15m", "FREQ=MINUTELY;INTERVAL=15"), ("Mon, thu", "FREQ=WEEKLY;BYDAY=MO,TH"), ("rrule:freq=monthly;byday=-1fr", "FREQ=MONTHLY;BYDAY=-1FR")] {
        assert_eq!(normalize(a).unwrap(), b);
    }
    for bad in ["", "sometimes", "every 0m", "every 30s", "FREQ=DAILY;COUNT=2;UNTIL=20260101", "FREQ=SECONDLY", "FREQ=WEEKLY;BYDAY=XX", "FREQ=WEEKLY;BYDAY=é", "FREQ=HOURLY;BYDAY=MO", "INTERVAL=2"] {
        assert!(normalize(bad).is_err(), "{bad:?} should be rejected");
    }
}

#[test]
fn daylight_saving_edges() {
    let ny = parse_tz("America/New_York").unwrap();
    // 02:30 doesn't exist on 8 March 2026, so it moves forward by the gap.
    assert_eq!(stamp(to_utc(dt("2026-03-08T02:30"), ny)), "2026-03-08T07:30:00.000Z");
    // 01:30 happens twice on 1 November 2026; the first one wins.
    assert_eq!(stamp(to_utc(dt("2026-11-01T01:30"), ny)), "2026-11-01T05:30:00.000Z");
    assert_eq!(stamp(to_utc(dt("2026-03-07T09:00"), ny)), "2026-03-07T14:00:00.000Z");
    assert_eq!(stamp(to_utc(dt("2026-03-09T09:00"), ny)), "2026-03-09T13:00:00.000Z");
}

#[test]
fn reads_times_people_write() {
    let tz = parse_tz("Asia/Kolkata").unwrap();
    let now: DateTime<Utc> = parse_stamp("2026-12-22T06:30:00Z").unwrap(); // Tuesday 12:00 in Kolkata
    for (a, b) in [
        ("2026-12-24 18:00", "2026-12-24T18:00:00"), ("2026-12-24T18:00:00Z", "2026-12-24T23:30:00"), ("2026-12-24 18:00+00:00", "2026-12-24T23:30:00"),
        ("tomorrow 9am", "2026-12-23T09:00:00"), ("today 6:15pm", "2026-12-22T18:15:00"), ("fri 18:00", "2026-12-25T18:00:00"),
        ("tue 9am", "2026-12-29T09:00:00"), ("tue 1pm", "2026-12-22T13:00:00"), ("in 1h30m", "2026-12-22T13:30:00"),
        ("11:00", "2026-12-23T11:00:00"), ("12am", "2026-12-23T00:00:00"), ("2026-12-24 at 6pm", "2026-12-24T18:00:00"),
    ] {
        assert_eq!(fmt_local(parse_when(a, tz, now).unwrap_or_else(|e| panic!("{a}: {e}"))), b, "{a}");
    }
    for bad in ["", "whenever", "25:00", "13pm", "2026-02-30 10:00", "in soon"] {
        assert!(parse_when(bad, tz, now).is_err(), "{bad:?} should be rejected");
    }
    assert_eq!(parse_duration("1h30m").unwrap(), 5400);
    assert!(parse_duration("5").is_err() && parse_duration("9999999999999999d").is_err());
}
