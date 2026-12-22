//! Turns stored events into the concrete occurrences people see and the scheduler runs.
use crate::error::{Error, Result};
use crate::model::*;
use crate::store::{read_occ, Store, OCC_COLS, ONCE};
use crate::time::*;
use chrono::{DateTime, Duration, NaiveTime, Utc};
use std::collections::HashMap;

/// How late a job can start and still count as on time.
pub const ON_TIME: i64 = 90;

/// Occurrences starting in `[from, to)`, with moves and deletions applied, in time order.
pub fn expand(e: &Event, occs: &[Occ], from: DateTime<Utc>, to: DateTime<Utc>, limit: usize) -> Vec<(String, DateTime<Utc>)> {
    let (Some(start), zone) = (e.local_start(), e.zone()) else { return vec![] };
    let Some(repeat) = &e.repeat else {
        let at = to_utc(start, zone);
        let gone = occs.iter().any(|o| o.status == "deleted");
        return if at >= from && at < to && !gone { vec![(ONCE.into(), at)] } else { vec![] };
    };
    let Ok(rule) = crate::recur::Rule::parse(repeat) else { return vec![] };
    let special: HashMap<&str, &Occ> = occs.iter().filter(|o| o.moved_to.is_some() || o.status == "deleted").map(|o| (o.key.as_str(), o)).collect();
    let cap = limit.saturating_add(special.len()).saturating_add(4);
    let base: Vec<(String, DateTime<Utc>)> = if rule.is_subdaily() {
        rule.between(to_utc(start, zone).naive_utc(), zone, from.naive_utc(), to.naive_utc(), cap)
            .into_iter().map(|t| (stamp(t.and_utc()), t.and_utc())).collect()
    } else {
        // Pad by a day so DST shifts can't push an occurrence out of the window.
        let pad = Duration::days(1);
        rule.between(start, zone, to_local(from, zone) - pad, to_local(to, zone) + pad, cap)
            .into_iter().map(|t| (fmt_local(t), to_utc(t, zone))).collect()
    };
    let mut out: Vec<_> = base.into_iter().filter(|(k, _)| !special.contains_key(k.as_str())).collect();
    for o in special.values().filter(|o| o.status != "deleted") {
        if let Some(at) = o.moved_to.as_deref().and_then(|m| parse_stamp(m).ok()) { out.push((o.key.clone(), at)); }
    }
    out.retain(|(_, at)| *at >= from && *at < to);
    out.sort_by_key(|x| x.1);
    out.truncate(limit);
    out
}

fn run_status(s: &str) -> Status {
    match s {
        "running" => Status::Running,
        "success" => Status::Succeeded,
        "missed" => Status::Missed,
        "interrupted" | "stopped" => Status::Interrupted,
        _ => Status::Failed,
    }
}

/// The first occurrence at or after `from`, however far away it is.
pub fn next_after(e: &Event, occs: &[Occ], from: DateTime<Utc>) -> Option<(String, DateTime<Utc>)> {
    let far = chrono::NaiveDate::from_ymd_opt(2200, 1, 1)?.and_time(NaiveTime::MIN).and_utc();
    expand(e, occs, from, far, 1).into_iter().next()
}

struct Ctx {
    occs: HashMap<String, Vec<Occ>>,
    runs: HashMap<(String, String), (String, String)>,
    files: HashMap<String, i64>,
}

impl Store {
    fn ctx(&self, events: &[Event]) -> Result<Ctx> {
        let mut occs: HashMap<String, Vec<Occ>> = HashMap::new();
        let mut runs = HashMap::new();
        let one = (events.len() == 1).then(|| events[0].id.clone());
        let filter = if one.is_some() { "event_id = ?1" } else { "?1 IS NULL" };
        let mut st = self.conn.prepare_cached(&format!("SELECT {OCC_COLS} FROM occurrences WHERE {filter}"))?;
        for o in st.query_map([&one], read_occ)? {
            let o = o?;
            occs.entry(o.event_id.clone()).or_default().push(o);
        }
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT event_id, scheduled_for, status, id FROM runs WHERE scheduled_for IS NOT NULL AND {filter} ORDER BY started_at, rowid"))?;
        for r in st.query_map([&one], |r| Ok(((r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?))))? {
            let (k, v) = r?;
            runs.insert(k, v);
        }
        let mut st = self.conn.prepare_cached("SELECT event_id, count(*) FROM attachments GROUP BY event_id")?;
        let files = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(Ctx { occs, runs, files })
    }

    fn item(&self, e: &Event, ctx: &Ctx, key: &str, at: Option<DateTime<Utc>>, superseded: bool, now: DateTime<Utc>) -> Item {
        let occ = ctx.occs.get(&e.id).and_then(|v| v.iter().find(|o| o.key == key));
        let zone = e.zone();
        let end = at.map(|a| {
            if e.all_day {
                let days = (e.duration / 1440).max(1);
                to_utc((to_local(a, zone).date() + Duration::days(days)).and_time(NaiveTime::MIN), zone)
            } else { a + Duration::minutes(e.duration) }
        });
        let run = at.and_then(|a| ctx.runs.get(&(e.id.clone(), stamp(a))));
        let snoozed = occ.and_then(|o| o.snoozed_until.as_deref()).and_then(|s| parse_stamp(s).ok());
        let marked = occ.map(|o| o.status.as_str()).unwrap_or("open");
        let status = if let Some((s, _)) = run { run_status(s) }
            else if marked == "done" { Status::Done }
            else if marked == "skipped" { Status::Skipped }
            else if at.is_none() { Status::Unscheduled }
            else {
                let (at, end) = (at.unwrap(), end.unwrap());
                match e.kind {
                    Kind::Job if at > now => if e.enabled { Status::Upcoming } else { Status::Paused },
                    Kind::Job if stamp(at) < e.created_at => Status::Skipped,
                    Kind::Job if !e.enabled => Status::Paused,
                    Kind::Job if now - at < Duration::seconds(ON_TIME) => Status::Upcoming,
                    Kind::Job => Status::Missed,
                    Kind::Manual if snoozed.is_some_and(|s| s > now) => Status::Snoozed,
                    // Only the latest open occurrence of a series is overdue; older ones have passed.
                    Kind::Manual if superseded => Status::Missed,
                    Kind::Manual if end <= now => Status::Overdue,
                    Kind::Manual => Status::Upcoming,
                }
            };
        Item {
            r#ref: if key == ONCE { e.id.clone() } else { format!("{}@{key}", e.id) },
            event_id: e.id.clone(), occurrence: key.into(), calendar_id: e.calendar_id.clone(), calendar: e.calendar.clone(),
            kind: e.kind, title: e.title.clone(), start: at.map(stamp), end: end.map(stamp),
            local: at.map(|a| fmt_local(to_local(a, zone))), tz: e.tz.clone(), all_day: e.all_day, repeat: e.repeat.clone(),
            moved: occ.is_some_and(|o| o.moved_to.is_some()), status,
            snoozed_until: snoozed.map(stamp), done_at: occ.and_then(|o| o.done_at.clone()),
            checked: occ.map(|o| o.checked.clone()).unwrap_or_default(), checklist_total: e.checklist.len(),
            attachments: ctx.files.get(&e.id).copied().unwrap_or(0), run_id: run.map(|r| r.1.clone()),
        }
    }

    /// Everything overlapping `[from, to)`. Jobs that repeat very often are capped per event.
    pub fn items(&self, from: DateTime<Utc>, to: DateTime<Utc>, now: DateTime<Utc>) -> Result<Vec<Item>> {
        let early = stamp(from - Duration::days(32));
        let events = self.events_raw("e.start_utc IS NOT NULL AND e.start_utc < ?2 AND (e.repeat IS NOT NULL OR e.start_utc >= ?1)", &[&early, &stamp(to)])?;
        self.items_for(&events, from, to, now)
    }

    pub fn items_for(&self, events: &[Event], from: DateTime<Utc>, to: DateTime<Utc>, now: DateTime<Utc>) -> Result<Vec<Item>> {
        let ctx = self.ctx(events)?;
        let mut out = vec![];
        for e in events {
            let occs = ctx.occs.get(&e.id).map(Vec::as_slice).unwrap_or(&[]);
            let len = if e.all_day { Duration::days((e.duration / 1440).max(1) + 1) } else { Duration::minutes(e.duration) };
            let hits = expand(e, occs, from - len, to, 2000);
            // The next start after the window decides whether the last visible one was superseded.
            let next = if e.repeat.is_some() && e.kind == Kind::Manual && to <= now { expand(e, occs, to, now, 1).first().map(|x| x.1) } else { None };
            for (i, (key, at)) in hits.iter().enumerate() {
                let after = hits.get(i + 1).map(|x| x.1).or(next);
                let it = self.item(e, &ctx, key, Some(*at), after.is_some_and(|n| n <= now), now);
                // Slots from before a job existed were never going to run.
                if e.kind == Kind::Job && it.run_id.is_none() && it.start.as_deref() < Some(&*e.created_at) { continue; }
                if it.start.as_deref() >= Some(&*stamp(from)) || it.end.as_deref() > Some(&*stamp(from)) { out.push(it); }
            }
        }
        out.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.title.cmp(&b.title)));
        Ok(out)
    }

    pub fn unscheduled(&self, now: DateTime<Utc>) -> Result<Vec<Item>> {
        let events = self.events_raw("e.start IS NULL ORDER BY e.created_at DESC, e.rowid DESC", &[])?;
        let ctx = self.ctx(&events)?;
        Ok(events.iter().map(|e| self.item(e, &ctx, ONCE, None, false, now)).collect())
    }

    pub fn overdue(&self, now: DateTime<Utc>) -> Result<Vec<Item>> {
        Ok(self.items(now - Duration::days(365), now, now)?.into_iter().filter(|i| i.status == Status::Overdue).collect())
    }

    /// The occurrence a bare event id means: the latest unfinished one, otherwise the next.
    pub fn current_key(&self, e: &Event, now: DateTime<Utc>) -> Result<String> {
        if e.repeat.is_none() { return Ok(ONCE.into()); }
        let occs = self.occs(&e.id)?;
        let open = |k: &str| !occs.iter().any(|o| o.key == k && o.status != "open");
        let past = expand(e, &occs, now - Duration::days(400), now + Duration::seconds(1), usize::MAX);
        if let Some((k, _)) = past.last().filter(|(k, _)| e.kind == Kind::Manual && open(k)) { return Ok(k.clone()); }
        let mut from = now;
        while let Some((k, at)) = next_after(e, &occs, from) {
            if open(&k) { return Ok(k); }
            from = at + Duration::seconds(1);
        }
        // Everything is finished: fall back to the last occurrence, however old.
        past.last().cloned().or_else(|| expand(e, &occs, e.key_instant(ONCE)? - Duration::days(1), now, usize::MAX).pop()).map(|x| x.0)
            .ok_or_else(|| Error::NotFound(format!("\"{}\" has no occurrences.", e.title)))
    }

    /// Resolves "id" or "id@occurrence".
    pub fn resolve(&self, r: &str, now: DateTime<Utc>) -> Result<(Event, String)> {
        // Keys chosen by the user may contain "@", so try the whole string first.
        if let Ok(e) = self.event(r) { let k = self.current_key(&e, now)?; return Ok((e, k)); }
        if let Some((id, key)) = r.rsplit_once('@') {
            let e = self.event(id)?;
            let key = if key == ONCE || key.ends_with('Z') { key.to_string() } else { fmt_local(parse_local(key)?) };
            return Ok((e, key));
        }
        self.event(r).and_then(|e| self.current_key(&e, now).map(|k| (e, k)))
    }

    pub fn item_at(&self, e: &Event, key: &str, now: DateTime<Utc>) -> Result<Item> {
        let ctx = self.ctx(std::slice::from_ref(e))?;
        let occs = ctx.occs.get(&e.id).cloned().unwrap_or_default();
        let at = occs.iter().find(|o| o.key == key).and_then(|o| o.moved_to.as_deref()).and_then(|m| parse_stamp(m).ok()).or_else(|| e.key_instant(key));
        let superseded = match at {
            Some(a) if e.repeat.is_some() && a < now => !expand(e, &occs, a + Duration::seconds(1), now, 1).is_empty(),
            _ => false,
        };
        Ok(self.item(e, &ctx, key, at, superseded, now))
    }

    /// Text search over everything written on an event. Every word must match.
    pub fn search(&self, query: &str, now: DateTime<Utc>) -> Result<Vec<Item>> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
        if words.is_empty() { return Ok(vec![]); }
        let mut hits = vec![];
        for e in self.events_raw("1 ORDER BY e.updated_at DESC", &[])? {
            let mut hay = format!("{}\n{}\n{}", e.title, e.notes, e.calendar);
            e.checklist.iter().for_each(|c| { hay.push('\n'); hay.push_str(&c.text); });
            e.copy.iter().for_each(|c| { hay.push('\n'); hay.push_str(&c.label); hay.push('\n'); hay.push_str(&c.text); });
            e.links.iter().for_each(|c| { hay.push('\n'); hay.push_str(&c.label); hay.push(' '); hay.push_str(&c.url); });
            if let Some(j) = &e.job { hay.push('\n'); hay.push_str(&j.run); }
            for a in self.attachments(&e.id)? { hay.push('\n'); hay.push_str(&a.name); }
            let hay = hay.to_lowercase();
            if words.iter().all(|w| hay.contains(w)) {
                let title = e.title.to_lowercase();
                hits.push((!words.iter().all(|w| title.contains(w)), e));
            }
        }
        hits.sort_by_key(|h| h.0);
        hits.iter().take(100).map(|(_, e)| {
            let key = self.current_key(e, now).unwrap_or_else(|_| ONCE.into());
            self.item_at(e, &key, now)
        }).collect()
    }
}
