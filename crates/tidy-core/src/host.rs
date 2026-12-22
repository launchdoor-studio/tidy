//! The background loop shared by the desktop app and `tidy daemon`.
use crate::error::Result;
use crate::model::*;
use crate::occur::{expand, ON_TIME};
use crate::runner::{self, Owner};
use crate::store::{new_id, Store};
use crate::time::*;
use chrono::{DateTime, Duration, NaiveTime, Utc};
use rusqlite::params;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Launch {
    pub run_id: String,
    pub event_id: String,
    pub at: DateTime<Utc>,
}

/// Decides what is due at `now` and claims it. Pure bookkeeping, so tests can drive the clock.
pub fn plan(store: &mut Store, owner: &str, now: DateTime<Utc>) -> Result<Vec<Launch>> {
    let mut out = vec![];
    for e in store.events_raw("e.job IS NOT NULL AND e.enabled AND e.start_utc <= ?1 AND (e.repeat IS NOT NULL OR e.start_utc > e.cursor)
        OR e.job IS NOT NULL AND e.enabled AND e.id IN (SELECT event_id FROM occurrences WHERE moved_to IS NOT NULL)", &[&stamp(now)])? {
        let l = store.tx(|s| {
            // Read again inside the transaction: the CLI may have just moved or paused it.
            let Ok(e) = s.event(&e.id) else { return Ok(None) };
            let Some(j) = e.job.clone().filter(|_| e.enabled) else { return Ok(None) };
            let tick = Duration::milliseconds(1);
            let from = (parse_stamp(&e.cursor)? + tick).max(now - Duration::days(31));
            let occs = s.occs(&e.id)?;
            let mut due = expand(&e, &occs, from, now + tick, usize::MAX);
            if due.is_empty() { return Ok(None); }
            s.conn.execute("UPDATE events SET cursor = ?2 WHERE id = ?1", params![e.id, stamp(now)])?;
            due.retain(|(k, _)| !occs.iter().any(|o| o.key == *k && o.status != "open"));
            let Some((_, at)) = due.last().cloned() else { return Ok(None) };
            let late = (now - at).num_seconds();
            let busy: bool = s.conn.query_row("SELECT EXISTS (SELECT 1 FROM runs WHERE event_id = ?1 AND status = 'running')", [&e.id], |r| r.get(0))?;
            let skip = if late > ON_TIME && (j.if_missed == IfMissed::Skip || j.if_missed == IfMissed::Run && late > j.grace) {
                Some(match due.len() { 1 => "Tidy wasn't running at the time.".to_string(), n => format!("Tidy wasn't running for {n} scheduled runs.") })
            } else if busy {
                Some("The previous run was still going.".into())
            } else { None };
            let id = new_id();
            let status = if skip.is_some() { "missed" } else { "running" };
            let n = s.conn.execute(
                "INSERT OR IGNORE INTO runs (id, event_id, scheduled_for, trigger, attempt, status, started_at, finished_at, error, owner) VALUES (?1,?2,?3,'schedule',1,?4,?5,?6,?7,?8)",
                params![id, e.id, stamp(at), status, stamp(now), skip.as_ref().map(|_| stamp(now)), skip, owner])?;
            if n == 0 { return Ok(None); }
            if let Some(why) = skip {
                if !busy || late > ON_TIME { s.notice("missed", Some(&e.id), None, &e.title, &why, Some(&format!("run:{id}")), now)?; }
                return Ok(None);
            }
            Ok(Some(Launch { run_id: id, event_id: e.id.clone(), at }))
        })?;
        out.extend(l);
    }
    Ok(out)
}

fn max_ahead(e: &Event) -> Duration {
    Duration::minutes(e.remind.iter().copied().max().unwrap_or(0))
}

/// When a manual occurrence should remind. All-day tasks count from 9:00 that morning.
fn remind_times(e: &Event, occ: Option<&Occ>, at: DateTime<Utc>) -> Vec<DateTime<Utc>> {
    if let Some(s) = occ.and_then(|o| o.snoozed_until.as_deref()).and_then(|s| parse_stamp(s).ok()) { return vec![s]; }
    let base = if e.all_day { to_utc(to_local(at, e.zone()).date().and_time(NaiveTime::from_hms_opt(9, 0, 0).unwrap()), e.zone()) } else { at };
    e.remind.iter().map(|m| base - Duration::minutes(*m)).collect()
}

/// Fires reminders due since the last call, once each however many processes ask.
pub fn remind(store: &mut Store, now: DateTime<Utc>) -> Result<usize> {
    store.tx(|s| {
        let cursor = s.setting("reminder_cursor")?.and_then(|c| parse_stamp(&c).ok());
        s.set_setting("reminder_cursor", &stamp(now))?;
        let Some(cursor) = cursor else { return Ok(0) };
        if cursor >= now { return Ok(0); }
        let mut due = vec![];
        let horizon = stamp(now + Duration::days(29));
        for e in s.events_raw("e.job IS NULL AND e.enabled AND e.start_utc <= ?1 AND (e.repeat IS NOT NULL OR e.start_utc > ?2 OR e.id IN (SELECT event_id FROM occurrences WHERE snoozed_until > ?3))",
            &[&horizon, &stamp(cursor - Duration::days(1)), &stamp(cursor)])? {
            let occs = s.occs(&e.id)?;
            let mut hits = expand(&e, &occs, cursor - Duration::days(1), now + max_ahead(&e) + Duration::days(1), 5000);
            for o in occs.iter().filter(|o| o.snoozed_until.is_some()) {
                if !hits.iter().any(|h| h.0 == o.key) {
                    let at = o.moved_to.as_deref().and_then(|m| parse_stamp(m).ok()).or_else(|| e.key_instant(&o.key));
                    if let Some(at) = at { hits.push((o.key.clone(), at)); }
                }
            }
            for (key, at) in hits {
                let occ = occs.iter().find(|o| o.key == key);
                if occ.is_some_and(|o| o.status != "open") { continue; }
                // After downtime, several reminders for one task collapse into the latest.
                if let Some(t) = remind_times(&e, occ, at).into_iter().filter(|t| *t > cursor && *t <= now).max() {
                    due.push((t, e.clone(), key, at));
                }
            }
        }
        due.sort_by_key(|d| d.0);
        let (late, fresh): (Vec<_>, Vec<_>) = due.into_iter().partition(|d| now - d.0 > Duration::minutes(10));
        let mut n = 0;
        if late.len() > 3 {
            let names: Vec<_> = late.iter().rev().take(3).map(|d| d.1.title.as_str()).collect();
            let body = format!("{} and {} more", names.join(", "), late.len() - 3);
            n += s.notice("reminder", None, None, &format!("{} reminders while you were away", late.len()), &body, None, now)? as usize;
        } else {
            for d in &late { n += fire(s, d, now)? as usize; }
        }
        for d in &fresh { n += fire(s, d, now)? as usize; }
        Ok(n)
    })
}

fn fire(s: &Store, (t, e, key, at): &(DateTime<Utc>, Event, String, DateTime<Utc>), now: DateTime<Utc>) -> Result<bool> {
    let mins = ((*at - now).num_seconds() as f64 / 60.0).round() as i64;
    let body = if e.all_day { "Today".to_string() } else {
        match mins {
            m if m >= 1440 => format!("In {} days", m / 1440),
            m if m >= 60 => format!("In {}h {}m", m / 60, m % 60),
            m if m > 0 => format!("In {m} min"),
            m if m > -10 => "Now".into(),
            _ => format!("Was due {}", to_local(*at, parse_tz(&s.tz())?).format("%a %-d %b, %H:%M")),
        }
    };
    s.notice("reminder", Some(&e.id), Some(key), &e.title, &body, Some(&format!("remind:{}:{key}:{}", e.id, stamp(*t))), now)
}

/// The next moment anything is due, looking at most a minute ahead.
fn next_wake(store: &Store, now: DateTime<Utc>) -> Result<DateTime<Utc>> {
    let mut wake = now + Duration::seconds(60);
    let horizon = stamp(now + Duration::days(29));
    let moved = "e.id IN (SELECT event_id FROM occurrences WHERE moved_to IS NOT NULL OR snoozed_until IS NOT NULL)";
    for e in store.events_raw(&format!("e.enabled AND e.start_utc <= ?1 AND (e.repeat IS NOT NULL OR e.start_utc > ?2 OR {moved})"),
        &[&horizon, &stamp(now - Duration::days(1))])? {
        let occs = store.occs(&e.id)?;
        if e.kind == Kind::Job {
            if let Some((_, at)) = expand(&e, &occs, now, wake, 1).first() { wake = wake.min(*at); }
            continue;
        }
        for s in occs.iter().filter_map(|o| parse_stamp(o.snoozed_until.as_deref()?).ok()).filter(|s| *s > now) { wake = wake.min(s); }
        for (key, at) in expand(&e, &occs, now - Duration::days(1), wake + max_ahead(&e) + Duration::days(1), 5000) {
            let occ = occs.iter().find(|o| o.key == key);
            for t in remind_times(&e, occ, at).into_iter().filter(|t| *t > now) { wake = wake.min(t); }
        }
    }
    Ok(wake)
}

#[derive(Debug, Clone)]
pub enum Signal {
    /// Something in the database changed, from any process.
    Changed,
    /// A new notice. `primary` is true when this process should show it natively.
    Notice { notice: Notice, primary: bool },
    Error(String),
}

pub struct Host {
    shutdown: Arc<AtomicBool>,
    active: Arc<AtomicUsize>,
    primary: Arc<AtomicBool>,
    owner: Arc<Owner>,
    home: PathBuf,
    thread: Option<std::thread::JoinHandle<()>>,
}

type Sink = Arc<dyn Fn(Signal) + Send + Sync>;

struct Active(Arc<AtomicUsize>);
impl Drop for Active {
    fn drop(&mut self) { self.0.fetch_sub(1, Ordering::SeqCst); }
}

/// Opened for reading and writing because Windows refuses to lock an append-only file.
fn lock_file(home: &Path) -> std::io::Result<File> {
    File::options().read(true).write(true).create(true).truncate(false).open(home.join("locks/scheduler"))
}

/// True while any process holds the scheduler lock.
pub fn scheduler_running(home: &Path) -> bool {
    lock_file(home).is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
}

impl Host {
    pub fn start(home: &Path, sink: impl Fn(Signal) + Send + Sync + 'static) -> Result<Host> {
        let store = Store::open(home)?;
        store.sweep_files();
        let host = Host {
            shutdown: Arc::default(), active: Arc::default(), primary: Arc::default(),
            owner: Arc::new(Owner::new(home)?), home: home.to_path_buf(), thread: None,
        };
        let (sd, ac, pr, ow, sink) = (host.shutdown.clone(), host.active.clone(), host.primary.clone(), host.owner.clone(), Arc::new(sink) as Sink);
        let thread = std::thread::Builder::new().name("tidy-host".into()).spawn(move || {
            runner::load_login_path();
            run_loop(store, sd, ac, pr, ow, sink)
        })?;
        Ok(Host { thread: Some(thread), ..host })
    }

    pub fn is_primary(&self) -> bool { self.primary.load(Ordering::SeqCst) }

    /// Runs a job now, in the background.
    pub fn run_now(&self, event: String, at: Option<DateTime<Utc>>) {
        spawn_run(&self.home, &self.owner, &self.shutdown, &self.active, event, at, None);
    }

    pub fn active_runs(&self) -> usize { self.active.load(Ordering::SeqCst) }

    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
        // Give scripts time to exit cleanly before the process goes away.
        for _ in 0..70 {
            if self.active_runs() == 0 { break; }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

fn spawn_run(home: &Path, owner: &Arc<Owner>, shutdown: &Arc<AtomicBool>, active: &Arc<AtomicUsize>, event: String, at: Option<DateTime<Utc>>, claimed: Option<String>) {
    let (home, owner, shutdown) = (home.to_path_buf(), owner.clone(), shutdown.clone());
    active.fetch_add(1, Ordering::SeqCst);
    let guard = Active(active.clone());
    std::thread::spawn(move || {
        let _guard = guard;
        let failed = claimed.clone();
        let r = Store::open(&home).and_then(|mut s| runner::execute(&mut s, &owner, &event, at, claimed, &shutdown, &mut |_| {}));
        if let (Err(e), Some(id)) = (r, failed) {
            if let Ok(s) = Store::open(&home) {
                let _ = s.conn.execute("UPDATE runs SET status = 'failed', error = ?2, finished_at = ?3 WHERE id = ?1 AND status = 'running'", params![id, e.to_string(), stamp(Utc::now())]);
            }
        }
    });
}

fn run_loop(mut store: Store, shutdown: Arc<AtomicBool>, active: Arc<AtomicUsize>, primary: Arc<AtomicBool>, owner: Arc<Owner>, sink: Sink) {
    let home = store.home.clone();
    let mut lock: Option<File> = None;
    let mut version = -1i64;
    let (mut wake, mut last) = (DateTime::<Utc>::MIN_UTC, Utc::now());
    let mut seen = store.last_notice().unwrap_or(0);
    let mut last_try = None::<std::time::Instant>;
    let mut last_error = String::new();
    while !shutdown.load(Ordering::SeqCst) {
        let mut step = || -> Result<()> {
            if lock.is_none() && last_try.is_none_or(|t| t.elapsed().as_secs() >= 3) {
                last_try = Some(std::time::Instant::now());
                let f = lock_file(&home)?;
                if f.try_lock().is_ok() {
                    lock = Some(f);
                    primary.store(true, Ordering::SeqCst);
                    wake = DateTime::<Utc>::MIN_UTC;
                    runner::recover(&mut store, Utc::now())?;
                    store.conn.execute("DELETE FROM notices WHERE created_at < ?1", [stamp(Utc::now() - Duration::days(30))])?;
                    sink(Signal::Changed);
                }
            }
            // data_version only moves for other connections, so our own writes don't echo.
            let v: i64 = store.conn.query_row("PRAGMA data_version", [], |r| r.get(0))?;
            let changed = v != version;
            if changed {
                version = v;
                sink(Signal::Changed);
            }
            let now = Utc::now();
            // A clock set backwards would otherwise leave us waiting for the old time.
            if lock.is_some() && (changed || now >= wake || now < last) {
                last = now;
                wake = DateTime::<Utc>::MIN_UTC;
                let launches = plan(&mut store, &owner.id, now)?;
                let fired = remind(&mut store, now)?;
                if !launches.is_empty() || fired > 0 { sink(Signal::Changed); }
                for l in launches { spawn_run(&home, &owner, &shutdown, &active, l.event_id, Some(l.at), Some(l.run_id)); }
                wake = next_wake(&store, now)?;
            }
            for n in store.notices_after(seen, 50)? {
                seen = n.id;
                sink(Signal::Notice { notice: n, primary: lock.is_some() });
            }
            Ok(())
        };
        match step() {
            Ok(()) => last_error.clear(),
            Err(e) => {
                let e = e.to_string();
                if e != last_error { sink(Signal::Error(e.clone())); last_error = e; }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}
