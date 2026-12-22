//! SQLite storage. Several processes (app, daemon, CLI) share one database, so every
//! read-modify-write happens inside an immediate transaction.
use crate::error::{invalid, Error, Result};
use crate::model::*;
use crate::recur::{self, Rule, Until};
use crate::time::*;
use chrono::{DateTime, Duration, NaiveDateTime, Timelike, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use std::path::{Path, PathBuf};

pub const ONCE: &str = "once";
pub const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = r#"
CREATE TABLE calendars (
  id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, color TEXT NOT NULL,
  sort INTEGER NOT NULL DEFAULT 0, hidden INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE events (
  id TEXT PRIMARY KEY, ext_key TEXT UNIQUE,
  calendar_id TEXT NOT NULL REFERENCES calendars(id) ON DELETE CASCADE,
  title TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '',
  start TEXT, start_utc TEXT, tz TEXT NOT NULL, duration INTEGER NOT NULL DEFAULT 30,
  all_day INTEGER NOT NULL DEFAULT 0, repeat TEXT,
  remind TEXT NOT NULL DEFAULT '[0]', checklist TEXT NOT NULL DEFAULT '[]',
  snippets TEXT NOT NULL DEFAULT '[]', links TEXT NOT NULL DEFAULT '[]',
  job TEXT, enabled INTEGER NOT NULL DEFAULT 1, cursor TEXT NOT NULL,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE INDEX events_start ON events(start_utc);
CREATE INDEX events_calendar ON events(calendar_id);
CREATE TABLE attachments (
  id TEXT PRIMARY KEY, event_id TEXT NOT NULL REFERENCES events(id) ON DELETE CASCADE,
  name TEXT NOT NULL, path TEXT NOT NULL, linked INTEGER NOT NULL, size INTEGER NOT NULL,
  source TEXT, sort INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX attachments_event ON attachments(event_id);
CREATE TABLE occurrences (
  event_id TEXT NOT NULL REFERENCES events(id) ON DELETE CASCADE, key TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'open', moved_to TEXT, snoozed_until TEXT, done_at TEXT,
  checked TEXT NOT NULL DEFAULT '[]', PRIMARY KEY (event_id, key)
);
CREATE TABLE runs (
  id TEXT PRIMARY KEY, event_id TEXT NOT NULL REFERENCES events(id) ON DELETE CASCADE,
  scheduled_for TEXT, trigger TEXT NOT NULL, attempt INTEGER NOT NULL DEFAULT 1,
  status TEXT NOT NULL, exit_code INTEGER, started_at TEXT NOT NULL, finished_at TEXT,
  error TEXT, owner TEXT NOT NULL DEFAULT '', stop INTEGER NOT NULL DEFAULT 0
);
-- A scheduled run can be claimed exactly once, whichever process gets there first.
CREATE UNIQUE INDEX runs_claim ON runs(event_id, scheduled_for, attempt) WHERE trigger = 'schedule';
CREATE INDEX runs_event ON runs(event_id, started_at);
CREATE INDEX runs_when ON runs(started_at);
CREATE TABLE notices (
  id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, event_id TEXT, occurrence TEXT,
  title TEXT NOT NULL, body TEXT NOT NULL, created_at TEXT NOT NULL, dedupe TEXT UNIQUE
);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
"#;

pub struct Store {
    pub conn: Connection,
    pub home: PathBuf,
}

pub fn default_home() -> PathBuf {
    std::env::var_os("TIDY_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| {
        dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("studio.launchdoor.tidy")
    })
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..10].to_string()
}

pub const PALETTE: [&str; 8] = [
    "#3E7BD6", "#2FA874", "#8A6FD1", "#E0795A", "#C99317", "#2C9DB5", "#C9568D", "#69738F",
];

const EVENT_COLS: &str = "e.id, e.ext_key, e.calendar_id, c.name, e.title, e.notes, e.start, e.tz, e.duration, e.all_day, e.repeat, e.remind, e.checklist, e.snippets, e.links, e.job, e.enabled, e.cursor, e.created_at, e.updated_at";

fn js<T: serde::de::DeserializeOwned>(r: &Row, i: usize) -> rusqlite::Result<T> {
    let s: String = r.get(i)?;
    serde_json::from_str(&s)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e)))
}

fn read_event(r: &Row) -> rusqlite::Result<Event> {
    let job = match r.get::<_, Option<String>>(15)? {
        Some(_) => Some(js::<Job>(r, 15)?),
        None => None,
    };
    Ok(Event {
        id: r.get(0)?, key: r.get(1)?, calendar_id: r.get(2)?, calendar: r.get(3)?,
        kind: if job.is_some() { Kind::Job } else { Kind::Manual },
        title: r.get(4)?, notes: r.get(5)?, start: r.get(6)?, tz: r.get(7)?, duration: r.get(8)?,
        all_day: r.get(9)?, repeat: r.get(10)?, remind: js(r, 11)?, checklist: js(r, 12)?,
        copy: js(r, 13)?, links: js(r, 14)?, job, enabled: r.get(16)?, cursor: r.get(17)?,
        created_at: r.get(18)?, updated_at: r.get(19)?, attachments: vec![],
    })
}

pub(crate) fn read_occ(r: &Row) -> rusqlite::Result<Occ> {
    Ok(Occ {
        event_id: r.get(0)?, key: r.get(1)?, status: r.get(2)?, moved_to: r.get(3)?,
        snoozed_until: r.get(4)?, done_at: r.get(5)?, checked: js(r, 6)?,
    })
}
pub(crate) const OCC_COLS: &str = "event_id, key, status, moved_to, snoozed_until, done_at, checked";

impl Event {
    pub fn local_start(&self) -> Option<NaiveDateTime> {
        self.start.as_deref().and_then(|s| parse_local(s).ok())
    }
    pub fn zone(&self) -> chrono_tz::Tz {
        self.tz.parse().unwrap_or(chrono_tz::UTC)
    }
    pub fn rule(&self) -> Option<Rule> {
        self.repeat.as_deref().and_then(|r| Rule::parse(r).ok())
    }
    /// The instant an occurrence key stands for, before any move.
    pub fn key_instant(&self, key: &str) -> Option<DateTime<Utc>> {
        if key == ONCE {
            return self.local_start().map(|t| to_utc(t, self.zone()));
        }
        if key.ends_with('Z') { parse_stamp(key).ok() } else { parse_local(key).ok().map(|t| to_utc(t, self.zone())) }
    }
}

impl Store {
    pub fn open_default() -> Result<Store> {
        Store::open(&default_home())
    }

    pub fn open(home: &Path) -> Result<Store> {
        std::fs::create_dir_all(home.join("logs"))?;
        std::fs::create_dir_all(home.join("attachments"))?;
        std::fs::create_dir_all(home.join("locks"))?;
        #[cfg(unix)]
        {
            // The database holds job secrets, so keep the folder private to the user.
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(home, std::fs::Permissions::from_mode(0o700))?;
        }
        let mut conn = Connection::open(home.join("tidy.db"))?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return invalid("This data was created by a newer version of Tidy. Update Tidy to open it.");
        }
        if version == 0 {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            // Another process may have created the schema while we waited.
            if tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 0 {
                tx.execute_batch(SCHEMA)?;
                tx.execute("INSERT INTO calendars VALUES (?1, 'Personal', ?2, 0, 0)", params![new_id(), PALETTE[0]])?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            tx.commit()?;
        }
        Ok(Store { conn, home: home.to_path_buf() })
    }

    /// Runs `f` in an immediate transaction; nested calls join the outer one.
    pub fn tx<T>(&mut self, f: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        if !self.conn.is_autocommit() {
            return f(self);
        }
        self.conn.execute_batch("BEGIN IMMEDIATE")?;
        match f(self).and_then(|v| self.conn.execute_batch("COMMIT").map(|_| v).map_err(Into::into)) {
            Ok(v) => Ok(v),
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    // ---- settings ----

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute("INSERT INTO settings VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", [key, value])?;
        Ok(())
    }

    /// The timezone new events use and times are shown in.
    pub fn tz(&self) -> String {
        self.setting("timezone").ok().flatten().filter(|t| parse_tz(t).is_ok()).unwrap_or_else(system_tz)
    }

    // ---- calendars ----

    pub fn calendars(&self) -> Result<Vec<Calendar>> {
        let mut st = self.conn.prepare_cached("SELECT id, name, color, sort, hidden FROM calendars ORDER BY sort, name")?;
        let rows = st.query_map([], |r| Ok(Calendar { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, sort: r.get(3)?, hidden: r.get(4)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn find_calendar(&self, id_or_name: &str) -> Result<Calendar> {
        let all = self.calendars()?;
        all.iter().find(|c| c.id == id_or_name || c.name.to_lowercase() == id_or_name.to_lowercase()).cloned().ok_or_else(|| {
            let names: Vec<_> = all.iter().map(|c| c.name.as_str()).collect();
            Error::NotFound(format!("No calendar called \"{id_or_name}\". Calendars: {}.", names.join(", ")))
        })
    }

    pub fn add_calendar(&mut self, name: &str, color: Option<&str>) -> Result<Calendar> {
        let name = name.trim().to_string();
        if name.is_empty() { return invalid("A calendar needs a name."); }
        let color = color.map(check_color).transpose()?;
        self.tx(|s| {
            let all = s.calendars()?;
            if all.iter().any(|c| c.name.to_lowercase() == name.to_lowercase()) {
                return Err(Error::Conflict(format!("A calendar called \"{name}\" already exists.")));
            }
            let color = color.unwrap_or_else(|| {
                PALETTE.iter().find(|p| !all.iter().any(|c| c.color == **p)).unwrap_or(&PALETTE[all.len() % 8]).to_string()
            });
            let cal = Calendar { id: new_id(), name, color, sort: all.iter().map(|c| c.sort).max().unwrap_or(0) + 1, hidden: false };
            s.conn.execute("INSERT INTO calendars VALUES (?1, ?2, ?3, ?4, 0)", params![cal.id, cal.name, cal.color, cal.sort])?;
            Ok(cal)
        })
    }

    pub fn update_calendar(&mut self, id: &str, name: Option<&str>, color: Option<&str>, hidden: Option<bool>) -> Result<Calendar> {
        let color = color.map(check_color).transpose()?;
        self.tx(|s| {
            let mut c = s.find_calendar(id)?;
            if let Some(n) = name.map(str::trim) {
                if n.is_empty() { return invalid("A calendar needs a name."); }
                if s.calendars()?.iter().any(|o| o.id != c.id && o.name.to_lowercase() == n.to_lowercase()) {
                    return Err(Error::Conflict(format!("A calendar called \"{n}\" already exists.")));
                }
                c.name = n.into();
            }
            if let Some(x) = color { c.color = x; }
            if let Some(h) = hidden { c.hidden = h; }
            s.conn.execute("UPDATE calendars SET name = ?2, color = ?3, hidden = ?4 WHERE id = ?1", params![c.id, c.name, c.color, c.hidden])?;
            Ok(c)
        })
    }

    pub fn calendar_event_count(&self, id: &str) -> Result<i64> {
        Ok(self.conn.query_row("SELECT count(*) FROM events WHERE calendar_id = ?1", [id], |r| r.get(0))?)
    }

    pub fn delete_calendar(&mut self, id: &str, force: bool) -> Result<Calendar> {
        let cal = self.tx(|s| {
            let c = s.find_calendar(id)?;
            if s.calendars()?.len() == 1 { return invalid("Tidy needs at least one calendar."); }
            let n = s.calendar_event_count(&c.id)?;
            if n > 0 && !force {
                return Err(Error::Conflict(format!("\"{}\" still has {n} events. Deleting it deletes them too.", c.name)));
            }
            s.conn.execute("DELETE FROM calendars WHERE id = ?1", [&c.id])?;
            Ok(c)
        })?;
        self.sweep_files();
        Ok(cal)
    }

    // ---- events ----

    fn events_where(&self, cond: &str, p: &[&dyn rusqlite::ToSql]) -> Result<Vec<Event>> {
        let sql = format!("SELECT {EVENT_COLS} FROM events e JOIN calendars c ON c.id = e.calendar_id WHERE {cond}");
        let mut st = self.conn.prepare_cached(&sql)?;
        let rows = st.query_map(p, read_event)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn events_raw(&self, cond: &str, p: &[&dyn rusqlite::ToSql]) -> Result<Vec<Event>> {
        self.events_where(cond, p)
    }

    pub fn all_events(&self) -> Result<Vec<Event>> {
        let mut out = self.events_where("1 ORDER BY e.start_utc", &[])?;
        for e in &mut out { e.attachments = self.attachments(&e.id)?; }
        Ok(out)
    }

    /// Finds an event by id, unique id prefix or external key.
    pub fn event(&self, id: &str) -> Result<Event> {
        let mut found = self.events_where("e.id = ?1 OR e.ext_key = ?1", &[&id])?;
        if found.is_empty() && id.len() >= 3 && id.chars().all(|c| c.is_ascii_hexdigit()) {
            found = self.events_where("e.id LIKE ?1 || '%'", &[&id])?;
        }
        match found.len() {
            0 => Err(Error::NotFound(format!("No event matches \"{id}\"."))),
            1 => {
                let mut e = found.remove(0);
                e.attachments = self.attachments(&e.id)?;
                Ok(e)
            }
            n => Err(Error::Conflict(format!("\"{id}\" matches {n} events. Use more of the id."))),
        }
    }

    pub fn attachments(&self, event: &str) -> Result<Vec<Attachment>> {
        let mut st = self.conn.prepare_cached("SELECT id, name, path, linked, size, source FROM attachments WHERE event_id = ?1 ORDER BY sort, rowid")?;
        let rows = st.query_map([event], |r| {
            let (path, linked): (String, bool) = (r.get(2)?, r.get(3)?);
            // Copied files are stored relative to the data folder so it can be moved.
            let path = if linked { PathBuf::from(path) } else { self.home.join(path) };
            Ok(Attachment { id: r.get(0)?, name: r.get(1)?, exists: path.is_file(), path: path.to_string_lossy().into(), linked, size: r.get(4)?, source: r.get(5)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn apply_patch(&self, e: &mut Event, p: &EventPatch, now: DateTime<Utc>) -> Result<()> {
        if let Some(k) = &p.key { e.key = Some(k.trim().to_string()).filter(|k| !k.is_empty()); }
        if let Some(t) = &p.title { e.title = t.trim().to_string(); }
        if e.title.is_empty() { return invalid("An event needs a title."); }
        if let Some(c) = &p.calendar {
            let c = self.find_calendar(c)?;
            (e.calendar_id, e.calendar) = (c.id, c.name);
        }
        if let Some(n) = &p.notes { e.notes = n.clone(); }
        if let Some(tz) = &p.tz { e.tz = parse_tz(tz)?.name().to_string(); }
        if let Some(a) = p.all_day { e.all_day = a; }
        if let Some(at) = &p.at {
            e.start = match at {
                Some(s) => Some(fmt_local(parse_when(s, e.zone(), now)?.with_nanosecond(0).unwrap())),
                None => None,
            };
        }
        if e.all_day {
            if let Some(t) = e.local_start() { e.start = Some(fmt_local(t.date().and_hms_opt(0, 0, 0).unwrap())); }
        }
        if let Some(d) = &p.duration {
            e.duration = d.minutes()?;
            if e.duration > 60 * 24 * 31 { return invalid("An event can last at most 31 days."); }
        }
        if let Some(r) = &p.repeat { e.repeat = r.as_deref().map(recur::normalize).transpose()?; }
        if e.repeat.is_some() && e.start.is_none() { return invalid("A repeating event needs a start time."); }
        if let Some(r) = &p.remind {
            let mut v = r.iter().map(Dur::minutes).collect::<Result<Vec<_>>>()?;
            v.sort();
            v.dedup();
            if v.iter().any(|m| *m > 60 * 24 * 28) { return invalid("Reminders can be at most 4 weeks ahead."); }
            e.remind = v;
        }
        if let Some(list) = &p.checklist {
            // Keep ids for unchanged text so ticked items stay ticked.
            let mut old = e.checklist.clone();
            e.checklist = list.iter().filter_map(|c| match c {
                CheckInput::Item(c) => Some(Check { id: if c.id.is_empty() { new_id() } else { c.id.clone() }, text: c.text.trim().into() }),
                CheckInput::Text(t) => {
                    let t = t.trim();
                    let id = old.iter().position(|o| o.text == t).map(|i| old.remove(i).id);
                    Some(Check { id: id.unwrap_or_else(new_id), text: t.into() })
                }
            }.filter(|c| !c.text.is_empty())).collect();
        }
        if let Some(c) = &p.copy { e.copy = c.clone(); }
        if let Some(l) = &p.links {
            for x in l {
                let scheme = x.url.split_once(':').map(|s| s.0.to_lowercase()).unwrap_or_default();
                if !matches!(scheme.as_str(), "http" | "https" | "mailto") {
                    return invalid(format!("\"{}\" isn't a web or email link. Start it with https:// or mailto:.", x.url));
                }
            }
            e.links = l.clone();
        }
        if let Some(j) = &p.job {
            e.job = match j {
                None => None,
                Some(j) => {
                    let mut job = e.job.take().unwrap_or_default();
                    patch_job(&mut job, j)?;
                    Some(job)
                }
            };
        }
        if let Some(x) = p.enabled { e.enabled = x; }
        e.kind = if e.job.is_some() { Kind::Job } else { Kind::Manual };
        if e.kind == Kind::Job && e.all_day { return invalid("A job needs a time, so it can't be all day."); }
        Ok(())
    }

    fn write_event(&self, e: &Event, insert: bool) -> Result<()> {
        if let Some(k) = &e.key {
            let taken: Option<String> = self.conn.query_row("SELECT id FROM events WHERE ext_key = ?1 AND id != ?2", [k, &e.id], |r| r.get(0)).optional()?;
            if taken.is_some() { return Err(Error::Conflict(format!("Another event already uses the key \"{k}\"."))); }
        }
        let utc = e.local_start().map(|t| stamp(to_utc(t, e.zone())));
        let sql = if insert {
            "INSERT INTO events (id, ext_key, calendar_id, title, notes, start, start_utc, tz, duration, all_day, repeat, remind, checklist, snippets, links, job, enabled, cursor, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20)"
        } else {
            "UPDATE events SET ext_key=?2, calendar_id=?3, title=?4, notes=?5, start=?6, start_utc=?7, tz=?8, duration=?9, all_day=?10, repeat=?11, remind=?12,
             checklist=?13, snippets=?14, links=?15, job=?16, enabled=?17, cursor=?18, created_at=?19, updated_at=?20 WHERE id=?1"
        };
        let j = |v: serde_json::Result<String>| v.map_err(Error::from);
        self.conn.execute(sql, params![
            e.id, e.key, e.calendar_id, e.title, e.notes, e.start, utc, e.tz, e.duration, e.all_day, e.repeat,
            j(serde_json::to_string(&e.remind))?, j(serde_json::to_string(&e.checklist))?, j(serde_json::to_string(&e.copy))?,
            j(serde_json::to_string(&e.links))?, e.job.as_ref().map(|x| j(serde_json::to_string(x))).transpose()?,
            e.enabled, e.cursor, e.created_at, e.updated_at
        ])?;
        Ok(())
    }

    pub fn create_event(&mut self, p: &EventPatch, now: DateTime<Utc>) -> Result<Event> {
        let files = self.prepare_files(p.attach.as_deref().unwrap_or(&[]), &[])?;
        let made = self.tx(|s| {
            let cal = s.calendars()?.into_iter().next().ok_or_else(|| Error::NotFound("There are no calendars.".into()))?;
            let mut e = Event {
                id: new_id(), key: None, calendar_id: cal.id, calendar: cal.name, kind: Kind::Manual, title: String::new(),
                notes: String::new(), start: None, tz: s.tz(), duration: 30, all_day: false, repeat: None, remind: vec![0],
                checklist: vec![], copy: vec![], links: vec![], job: None, enabled: true, attachments: vec![],
                created_at: stamp(now), updated_at: stamp(now), cursor: stamp(now),
            };
            s.apply_patch(&mut e, p, now)?;
            s.write_event(&e, true)?;
            for (i, f) in files.iter().enumerate() { s.insert_file(&e.id, f, i as i64)?; }
            s.event(&e.id)
        });
        if made.is_err() { self.sweep_files(); }
        made
    }

    /// Updates a whole series, or from `key` onwards with `Scope::Following`.
    pub fn update_event(&mut self, id: &str, p: &EventPatch, scope: Scope, key: Option<&str>, now: DateTime<Utc>) -> Result<Event> {
        if scope == Scope::This { return invalid("Only the time of a single occurrence can change. Use move for that."); }
        let current = self.event(id)?;
        let files = p.attach.as_ref().map(|a| self.prepare_files(a, &current.attachments)).transpose()?;
        let done = self.tx(|s| {
            let mut e = s.event(id)?;
            if scope == Scope::Following {
                let key = key.ok_or_else(|| Error::Invalid("Say which occurrence to change from.".into()))?;
                e = s.split(&e, key, now)?;
            }
            let before = (e.start.clone(), e.tz.clone(), e.repeat.clone(), e.enabled, e.job.is_some());
            s.apply_patch(&mut e, p, now)?;
            if before != (e.start.clone(), e.tz.clone(), e.repeat.clone(), e.enabled, e.job.is_some()) {
                // A changed schedule starts fresh; it never fires for times already past.
                e.cursor = stamp(now);
                if e.repeat.is_none() && before.2.is_some() || e.repeat.is_some() && before.2.is_none() {
                    // Keys mean something else now, so leftover state can't be matched.
                    s.conn.execute("DELETE FROM occurrences WHERE event_id = ?1", [&e.id])?;
                } else if before.0 != e.start {
                    s.conn.execute("UPDATE occurrences SET snoozed_until = NULL WHERE event_id = ?1", [&e.id])?;
                }
            }
            e.updated_at = stamp(now);
            s.write_event(&e, false)?;
            if let Some(files) = &files {
                s.conn.execute("DELETE FROM attachments WHERE event_id = ?1", [&e.id])?;
                for (i, f) in files.iter().enumerate() { s.insert_file(&e.id, f, i as i64)?; }
            }
            s.event(&e.id)
        });
        if files.is_some() { self.sweep_files(); }
        done
    }

    /// Ends a series before `key` and returns a new series that starts there.
    fn split(&mut self, e: &Event, key: &str, now: DateTime<Utc>) -> Result<Event> {
        let (Some(mut rule), Some(start)) = (e.rule(), e.local_start()) else {
            return invalid("Only repeating events can be changed from one occurrence onwards.");
        };
        let at = e.key_instant(key).ok_or_else(|| Error::Invalid(format!("Unknown occurrence \"{key}\".")))?;
        let zone = e.zone();
        let first = to_utc(start, zone);
        if at <= first { return Ok(e.clone()); }
        let mut old = e.clone();
        let mut new = e.clone();
        let sub = rule.is_subdaily();
        let (a, b) = if sub { (first.naive_utc(), at.naive_utc()) } else { (start, parse_local(key)?) };
        if let Some(c) = rule.count {
            let used = rule.between(a, zone, a, b, usize::MAX).len() as u32;
            if used >= c { return invalid("That occurrence is past the end of the series."); }
            rule.count = Some(c - used);
            new.repeat = Some(rule.to_string());
        }
        let mut capped = e.rule().unwrap();
        capped.count = None;
        capped.until = Some(if sub { Until::Utc(at - Duration::seconds(1)) } else { Until::Local(b - Duration::seconds(1)) });
        old.repeat = Some(capped.to_string());
        old.updated_at = stamp(now);
        new.id = new_id();
        new.key = None;
        new.start = Some(fmt_local(if sub { to_local(at, zone) } else { b }));
        new.created_at = stamp(now);
        self.write_event(&old, false)?;
        self.write_event(&new, true)?;
        self.conn.execute("UPDATE occurrences SET event_id = ?1 WHERE event_id = ?2 AND key >= ?3", params![new.id, e.id, key])?;
        // Copied files are shared by both series; sweep_files keeps anything still referenced.
        let mut st = self.conn.prepare("SELECT name, path, linked, size, source, sort FROM attachments WHERE event_id = ?1")?;
        let rows: Vec<(String, String, bool, i64, Option<String>, i64)> = st
            .query_map([&e.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?;
        for (name, path, linked, size, source, sort) in rows {
            self.conn.execute("INSERT INTO attachments VALUES (?1,?2,?3,?4,?5,?6,?7,?8)", params![new_id(), new.id, name, path, linked, size, source, sort])?;
        }
        self.event(&new.id)
    }

    /// Moves an occurrence to a new local time in the event's own timezone.
    pub fn move_to(&mut self, id: &str, key: &str, to: NaiveDateTime, scope: Scope, now: DateTime<Utc>) -> Result<Event> {
        self.tx(|s| {
            let mut e = s.event(id)?;
            let to = if e.all_day { to.date().and_hms_opt(0, 0, 0).unwrap() } else { to };
            if e.repeat.is_none() {
                let p = EventPatch { at: Some(Some(fmt_local(to))), ..Default::default() };
                return s.update_event(&e.id, &p, Scope::All, None, now);
            }
            let at = e.key_instant(key).ok_or_else(|| Error::Invalid(format!("Unknown occurrence \"{key}\".")))?;
            if scope == Scope::This {
                let target = to_utc(to, e.zone());
                s.occ_edit(&e.id, key, |o| {
                    o.moved_to = Some(stamp(target)).filter(|_| target != at);
                    o.snoozed_until = None;
                })?;
                return s.event(&e.id);
            }
            if scope == Scope::Following { e = s.split(&e, key, now)?; }
            let zone = e.zone();
            let mut rule = e.rule().ok_or_else(|| Error::Invalid("This event's repeat rule can't be read.".into()))?;
            let delta = to - to_local(at, zone);
            let days = (to.date() - to_local(at, zone).date()).num_days();
            rule.shift_days(days)?;
            if let Some(Until::Local(u)) = &mut rule.until { *u += delta; }
            if let Some(Until::Utc(u)) = &mut rule.until { *u += delta; }
            e.start = e.local_start().map(|t| fmt_local(t + delta));
            e.repeat = Some(rule.to_string());
            e.cursor = stamp(now);
            e.updated_at = stamp(now);
            s.write_event(&e, false)?;
            // Carry completion and ticks over to the shifted occurrences.
            let occs = s.occs(&e.id)?;
            s.conn.execute("DELETE FROM occurrences WHERE event_id = ?1", [&e.id])?;
            for mut o in occs {
                o.key = if o.key.ends_with('Z') { stamp(parse_stamp(&o.key)? + delta) } else { fmt_local(parse_local(&o.key)? + delta) };
                s.write_occ(&o)?;
            }
            s.event(&e.id)
        })
    }

    pub fn delete_event(&mut self, id: &str, scope: Scope, key: Option<&str>, now: DateTime<Utc>) -> Result<Event> {
        let e = self.tx(|s| {
            let e = s.event(id)?;
            match (scope, key) {
                (Scope::This, Some(k)) if e.repeat.is_some() => s.set_status(&e.id, k, "deleted", now)?,
                (Scope::Following, Some(k)) if e.repeat.is_some() => {
                    let new = s.split(&e, k, now)?;
                    s.conn.execute("DELETE FROM events WHERE id = ?1", [&new.id])?;
                }
                _ => { s.conn.execute("DELETE FROM events WHERE id = ?1", [&e.id])?; }
            }
            Ok(e)
        })?;
        self.sweep_files();
        Ok(e)
    }

    // ---- occurrences ----

    pub fn occs(&self, event: &str) -> Result<Vec<Occ>> {
        let mut st = self.conn.prepare_cached(&format!("SELECT {OCC_COLS} FROM occurrences WHERE event_id = ?1"))?;
        let rows = st.query_map([event], read_occ)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn occ(&self, event: &str, key: &str) -> Result<Occ> {
        let sql = format!("SELECT {OCC_COLS} FROM occurrences WHERE event_id = ?1 AND key = ?2");
        Ok(self.conn.query_row(&sql, [event, key], read_occ).optional()?.unwrap_or_else(|| Occ {
            event_id: event.into(), key: key.into(), status: "open".into(), ..Default::default()
        }))
    }

    fn write_occ(&self, o: &Occ) -> Result<()> {
        self.conn.execute("INSERT OR REPLACE INTO occurrences VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![o.event_id, o.key, o.status, o.moved_to, o.snoozed_until, o.done_at, serde_json::to_string(&o.checked)?])?;
        Ok(())
    }

    pub fn occ_edit(&mut self, event: &str, key: &str, f: impl FnOnce(&mut Occ)) -> Result<Occ> {
        self.tx(|s| {
            let e = s.event(event)?;
            s.check_key(&e, key)?;
            let mut o = s.occ(&e.id, key)?;
            f(&mut o);
            s.write_occ(&o)?;
            Ok(o)
        })
    }

    /// Rejects keys that aren't real occurrences, so a typo can't store orphaned state.
    fn check_key(&self, e: &Event, key: &str) -> Result<()> {
        let bad = || Error::NotFound(format!("\"{}\" has no occurrence at {key}.", e.title));
        match (e.repeat.is_some(), key == ONCE) {
            (false, true) => Ok(()),
            (true, false) => {
                let at = e.key_instant(key).ok_or_else(bad)?;
                let hit = crate::occur::expand(e, &[], at, at + Duration::seconds(1), 4);
                if hit.iter().any(|h| h.0 == key) { Ok(()) } else { Err(bad()) }
            }
            _ => Err(bad()),
        }
    }

    pub fn set_status(&mut self, event: &str, key: &str, status: &str, now: DateTime<Utc>) -> Result<()> {
        self.tx(|s| {
            let e = s.event(event)?;
            if e.kind == Kind::Job && status == "done" {
                return invalid("Jobs finish by running. Use run instead.");
            }
            let before = s.occ(&e.id, key)?.status;
            s.occ_edit(&e.id, key, |o| {
                o.status = status.into();
                o.done_at = Some(stamp(now)).filter(|_| status == "done");
                if status != "open" { o.snoozed_until = None; }
            })?;
            if status == "done" && before != "done" {
                s.notice("done", Some(&e.id), Some(key), &e.title, "Marked as done", None, now)?;
            }
            Ok(())
        })
    }

    pub fn snooze(&mut self, event: &str, key: &str, until: DateTime<Utc>) -> Result<()> {
        if self.event(event)?.kind == Kind::Job { return invalid("Jobs can't be snoozed. Move them instead."); }
        self.occ_edit(event, key, |o| {
            o.status = "open".into();
            o.done_at = None;
            o.snoozed_until = Some(stamp(until));
        })?;
        Ok(())
    }

    pub fn set_check(&mut self, event: &str, key: &str, item: &str, on: bool) -> Result<Occ> {
        let e = self.event(event)?;
        let id = e.checklist.iter().find(|c| c.id == item || c.text.to_lowercase() == item.to_lowercase())
            .or_else(|| item.parse::<usize>().ok().and_then(|n| e.checklist.get(n.checked_sub(1)?)))
            .map(|c| c.id.clone())
            .ok_or_else(|| Error::NotFound(format!("No checklist item matches \"{item}\".")))?;
        self.occ_edit(&e.id, key, |o| {
            o.checked.retain(|x| *x != id);
            if on { o.checked.push(id); }
        })
    }

    // ---- attachments ----

    /// Copies files before the transaction so a large video never holds the database lock.
    fn prepare_files(&self, inputs: &[AttachInput], existing: &[Attachment]) -> Result<Vec<NewFile>> {
        let mut out = vec![];
        let result = (|| -> Result<()> {
            for a in inputs {
                let (path, link) = match a { AttachInput::Path(p) => (p, false), AttachInput::Full { path, link } => (path, *link) };
                let src = std::fs::canonicalize(expand_home(path)).map_err(|_| Error::NotFound(format!("File not found: {path}")))?;
                let meta = src.metadata()?;
                if !meta.is_file() { return invalid(format!("{path} isn't a file.")); }
                let name = src.file_name().unwrap_or_default().to_string_lossy().to_string();
                let modified = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0);
                let source = format!("{}|{}|{modified}", src.display(), meta.len());
                // Re-applying the same file, or passing back a stored one, keeps the current copy.
                let same = existing.iter().find(|x| x.linked == link && x.exists && (x.source.as_deref() == Some(&source) || Path::new(&x.path) == src
                    || std::fs::canonicalize(&x.path).is_ok_and(|p| p == src)));
                if let Some(x) = same {
                    let rel = if link { x.path.clone() } else { Path::new(&x.path).strip_prefix(&self.home).unwrap_or(Path::new(&x.path)).to_string_lossy().into() };
                    out.push(NewFile { name: x.name.clone(), path: rel, linked: link, size: x.size, source: x.source.clone().unwrap_or(source) });
                    continue;
                }
                let stored = if link { src.to_string_lossy().to_string() } else {
                    let rel = format!("attachments/{}/{name}", new_id());
                    let dest = self.home.join(&rel);
                    std::fs::create_dir_all(dest.parent().unwrap())?;
                    out.push(NewFile { name: name.clone(), path: rel.clone(), linked: false, size: meta.len() as i64, source: source.clone() });
                    std::fs::copy(&src, &dest)?;
                    continue;
                };
                out.push(NewFile { name, path: stored, linked: link, size: meta.len() as i64, source });
            }
            Ok(())
        })();
        if let Err(e) = result {
            let kept: Vec<_> = existing.iter().map(|x| PathBuf::from(&x.path)).collect();
            for f in out.iter().filter(|f| !f.linked) {
                let p = self.home.join(&f.path);
                if !kept.contains(&p) { let _ = std::fs::remove_dir_all(p.parent().unwrap()); }
            }
            return Err(e);
        }
        Ok(out)
    }

    fn insert_file(&self, event: &str, f: &NewFile, sort: i64) -> Result<()> {
        self.conn.execute("INSERT INTO attachments VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![new_id(), event, f.name, f.path, f.linked, f.size, f.source, sort])?;
        Ok(())
    }

    pub fn add_files(&mut self, event: &str, inputs: &[AttachInput]) -> Result<Event> {
        let e = self.event(event)?;
        let files = self.prepare_files(inputs, &[])?;
        self.tx(|s| {
            let base: i64 = s.conn.query_row("SELECT coalesce(max(sort), -1) + 1 FROM attachments WHERE event_id = ?1", [&e.id], |r| r.get(0))?;
            for (i, f) in files.iter().enumerate() { s.insert_file(&e.id, f, base + i as i64)?; }
            s.event(&e.id)
        })
    }

    pub fn remove_file(&mut self, event: &str, file: &str) -> Result<Event> {
        let e = self.event(event)?;
        let a = e.attachments.iter().find(|a| a.id == file || a.name == file)
            .ok_or_else(|| Error::NotFound(format!("No attachment called \"{file}\".")))?;
        self.conn.execute("DELETE FROM attachments WHERE id = ?1", [&a.id])?;
        self.sweep_files();
        self.event(&e.id)
    }

    /// Deletes stored copies nothing refers to. Recent folders are left alone because
    /// another process may still be copying into them.
    pub fn sweep_files(&self) {
        let sweep = || -> Result<()> {
            let mut st = self.conn.prepare("SELECT path FROM attachments WHERE linked = 0")?;
            let used: std::collections::HashSet<String> = st.query_map([], |r| r.get::<_, String>(0))?
                .filter_map(|p| p.ok()).filter_map(|p| p.split('/').nth(1).map(String::from)).collect();
            for d in std::fs::read_dir(self.home.join("attachments"))?.flatten() {
                let old = d.metadata()?.modified()?.elapsed().is_ok_and(|a| a.as_secs() > 3600);
                if old && !used.contains(&*d.file_name().to_string_lossy()) { let _ = std::fs::remove_dir_all(d.path()); }
            }
            Ok(())
        };
        let _ = sweep();
    }

    // ---- notices and runs ----

    #[allow(clippy::too_many_arguments)]
    pub fn notice(&self, kind: &str, event: Option<&str>, key: Option<&str>, title: &str, body: &str, dedupe: Option<&str>, now: DateTime<Utc>) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO notices (kind, event_id, occurrence, title, body, created_at, dedupe) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![kind, event, key, title, body, stamp(now), dedupe])?;
        Ok(n > 0)
    }

    pub fn notices_after(&self, id: i64, limit: i64) -> Result<Vec<Notice>> {
        let mut st = self.conn.prepare_cached("SELECT id, kind, event_id, occurrence, title, body, created_at FROM notices WHERE id > ?1 ORDER BY id LIMIT ?2")?;
        let rows = st.query_map([id, limit], |r| Ok(Notice {
            id: r.get(0)?, kind: r.get(1)?, event_id: r.get(2)?, occurrence: r.get(3)?, title: r.get(4)?, body: r.get(5)?, created_at: r.get(6)?,
        }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn last_notice(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT coalesce(max(id), 0) FROM notices", [], |r| r.get(0))?)
    }

    pub fn log_path(&self, run: &str) -> PathBuf {
        self.home.join("logs").join(format!("{run}.log"))
    }

    fn runs_where(&self, cond: &str, p: &[&dyn rusqlite::ToSql]) -> Result<Vec<Run>> {
        let sql = format!("SELECT r.id, r.event_id, e.title, r.scheduled_for, r.trigger, r.attempt, r.status, r.exit_code, r.started_at, r.finished_at, r.error
                           FROM runs r JOIN events e ON e.id = r.event_id WHERE {cond}");
        let mut st = self.conn.prepare_cached(&sql)?;
        let rows = st.query_map(p, |r| {
            let id: String = r.get(0)?;
            Ok(Run { log: self.log_path(&id).to_string_lossy().into(), id, event_id: r.get(1)?, title: r.get(2)?, scheduled_for: r.get(3)?, trigger: r.get(4)?,
                attempt: r.get(5)?, status: r.get(6)?, exit_code: r.get(7)?, started_at: r.get(8)?, finished_at: r.get(9)?, error: r.get(10)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn runs(&self, event: Option<&str>, limit: i64) -> Result<Vec<Run>> {
        match event {
            Some(e) => self.runs_where("r.event_id = ?1 ORDER BY r.started_at DESC, r.rowid DESC LIMIT ?2", &[&e, &limit]),
            None => self.runs_where("1 ORDER BY r.started_at DESC, r.rowid DESC LIMIT ?1", &[&limit]),
        }
    }

    pub fn run(&self, id: &str) -> Result<Run> {
        let mut r = self.runs_where("r.id LIKE ?1 || '%' LIMIT 2", &[&id])?;
        match r.len() {
            1 => Ok(r.remove(0)),
            0 => Err(Error::NotFound(format!("No run matches \"{id}\"."))),
            _ => Err(Error::Conflict(format!("\"{id}\" matches several runs. Use more of the id."))),
        }
    }

    pub fn stop_run(&self, id: &str) -> Result<Run> {
        let r = self.run(id)?;
        if self.conn.execute("UPDATE runs SET stop = 1 WHERE id = ?1 AND status = 'running'", [&r.id])? == 0 {
            return invalid("That run has already finished.");
        }
        Ok(r)
    }
}

struct NewFile {
    name: String,
    path: String,
    linked: bool,
    size: i64,
    source: String,
}

fn patch_job(j: &mut Job, p: &JobPatch) -> Result<()> {
    if let Some(r) = &p.run {
        j.run = r.trim().to_string();
        let path = expand_home(&j.run);
        if path.is_file() {
            // Absolute but not canonical: resolving symlinks would break virtualenv shims.
            j.run = std::path::absolute(&path)?.to_string_lossy().into();
        } else if j.run.contains(['/', '\\']) {
            return Err(Error::NotFound(format!("Script not found: {}", j.run)));
        }
    }
    if j.run.is_empty() { return invalid("A job needs a script or program to run."); }
    if let Some(w) = &p.with { j.with = w.clone().filter(|s| !s.trim().is_empty()); }
    if let Some(a) = &p.args { j.args = a.clone(); }
    if let Some(env) = &p.env {
        if let Some(k) = env.keys().find(|k| k.is_empty() || k.contains(['=', '\0'])) {
            return invalid(format!("\"{k}\" isn't a valid environment variable name."));
        }
        let old = std::mem::take(&mut j.env);
        j.env = env.iter().map(|(k, v)| (k.clone(), v.clone().or_else(|| old.get(k).cloned().flatten()))).collect();
    }
    if let Some(c) = &p.cwd { j.cwd = c.clone().filter(|s| !s.trim().is_empty()); }
    if let Some(t) = &p.timeout { j.timeout = t.seconds()?; }
    if let Some(r) = p.retries {
        if r > 20 { return invalid("A job can retry at most 20 times."); }
        j.retries = r;
    }
    if let Some(d) = &p.retry_delay { j.retry_delay = d.seconds()?; }
    if let Some(m) = p.if_missed { j.if_missed = m; }
    if let Some(g) = &p.grace { j.grace = g.seconds()?; }
    if let Some(n) = p.notify_success { j.notify_success = n; }
    if let Some(n) = p.notify_failure { j.notify_failure = n; }
    Ok(())
}

pub fn expand_home(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => dirs::home_dir().unwrap_or_default().join(rest),
        None => PathBuf::from(p),
    }
}

fn check_color(c: &str) -> Result<String> {
    let c = c.trim();
    let hex = c.strip_prefix('#').unwrap_or(c);
    if hex.len() == 6 && hex.chars().all(|x| x.is_ascii_hexdigit()) {
        Ok(format!("#{}", hex.to_uppercase()))
    } else {
        invalid(format!("\"{c}\" isn't a colour. Use a hex value like #3E7BD6."))
    }
}
