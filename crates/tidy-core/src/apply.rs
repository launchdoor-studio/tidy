//! Declarative bulk setup: the same file can be applied again without duplicates.
use crate::error::{Error, Result};
use crate::model::*;
use crate::store::Store;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarSpec { pub name: String, pub color: Option<String> }

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    #[serde(default)]
    pub calendars: Vec<CalendarSpec>,
    #[serde(default)]
    pub events: Vec<EventPatch>,
}

#[derive(Debug, Serialize)]
pub struct Applied { pub key: String, pub id: String, pub title: String, pub action: &'static str }

fn anchor(p: &mut String, base: &Path) {
    let full = crate::store::expand_home(p);
    if full.is_relative() { *p = base.join(full).to_string_lossy().into(); }
}

/// Applies everything or nothing. Relative paths are resolved from `base`.
pub fn apply(store: &mut Store, mut plan: Plan, base: &Path, dry: bool, now: DateTime<Utc>) -> Result<Vec<Applied>> {
    let mut keys = std::collections::HashSet::new();
    for (i, e) in plan.events.iter_mut().enumerate() {
        let key = e.key.clone().filter(|k| !k.trim().is_empty())
            .ok_or_else(|| Error::Invalid(format!("Event {} needs a \"key\" so applying again can find it.", i + 1)))?;
        if !keys.insert(key.clone()) { return Err(Error::Conflict(format!("The key \"{key}\" is used twice."))); }
        for a in e.attach.iter_mut().flatten() {
            match a { AttachInput::Path(p) | AttachInput::Full { path: p, .. } => anchor(p, base) }
        }
        if let Some(Some(j)) = &mut e.job {
            // A bare name like "ffmpeg" is a program on PATH unless a file by that name is here.
            if let Some(r) = &mut j.run { if r.contains(['/', '\\']) || base.join(&*r).is_file() { anchor(r, base); } }
            if let Some(Some(c)) = &mut j.cwd { anchor(c, base); }
        }
    }
    let mut out = vec![];
    let mut work = |s: &mut Store| -> Result<()> {
        for c in &plan.calendars {
            match s.find_calendar(&c.name) {
                Ok(old) => { if let Some(col) = &c.color { s.update_calendar(&old.id, None, Some(col), None)?; } }
                Err(_) => { s.add_calendar(&c.name, c.color.as_deref())?; }
            }
        }
        for p in &plan.events {
            let key = p.key.clone().unwrap();
            let existing = s.conn.query_row("SELECT id FROM events WHERE ext_key = ?1", [&key], |r| r.get::<_, String>(0)).ok();
            let mut p = p.clone();
            if dry && existing.is_none() {
                // Check new files exist without copying them.
                for a in p.attach.iter_mut().flatten() {
                    let (AttachInput::Path(x) | AttachInput::Full { path: x, .. }) = a;
                    *a = AttachInput::Full { path: x.clone(), link: true };
                }
            }
            let p = &p;
            let (e, action) = match existing {
                Some(id) => {
                    let before = s.event(&id)?;
                    let mut after = s.update_event(&id, p, Scope::All, None, now)?;
                    let same = { after.updated_at = before.updated_at.clone(); after.cursor = before.cursor.clone(); same(&before, &after) };
                    (after, if same { "unchanged" } else { "updated" })
                }
                None => (s.create_event(p, now)?, "created"),
            };
            out.push(Applied { key, id: e.id, title: e.title, action });
        }
        if dry { Err(Error::Conflict("dry run".into())) } else { Ok(()) }
    };
    match store.tx(|s| work(s)) {
        Err(Error::Conflict(m)) if dry && m == "dry run" => { store.sweep_files(); Ok(out) }
        Err(e) => { store.sweep_files(); Err(e) }
        Ok(()) => Ok(out),
    }
}

fn same(a: &Event, b: &Event) -> bool {
    let strip = |e: &Event| {
        let mut v = serde_json::to_value(e).unwrap_or_default();
        v["attachments"] = e.attachments.iter().map(|a| serde_json::json!([a.name, a.path])).collect();
        v
    };
    strip(a) == strip(b)
}
