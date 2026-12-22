//! Imports lists and tasks from the Flutter version of Tidy.
use crate::error::{Error, Result};
use crate::model::*;
use crate::store::Store;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldList { id: String, name: String, color_value: i64 }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldTask { id: String, list_id: String, parent_id: Option<String>, title: String, #[serde(default)] completed: bool, sort_order: i64 }

#[derive(Deserialize)]
struct OldData { lists: Vec<OldList>, tasks: Vec<OldTask> }

#[derive(Debug, Default, Serialize)]
pub struct Imported { pub calendars: usize, pub tasks: usize, pub already_there: usize }

pub fn find() -> Option<PathBuf> {
    let id = "com.maskedsyntax.tidy";
    let mut paths = vec![];
    if let Some(h) = dirs::home_dir() {
        paths.push(h.join(format!("Library/Containers/{id}/Data/Library/Application Support/{id}/tidy/todos.json")));
    }
    if let Some(d) = dirs::data_dir() { paths.push(d.join(id).join("tidy/todos.json")); }
    paths.into_iter().find(|p| p.is_file())
}

/// Lists become calendars, top-level tasks become unscheduled tasks and subtasks become
/// their checklists. Safe to run twice; the old file is only read.
pub fn import(store: &mut Store, path: &Path, now: DateTime<Utc>) -> Result<Imported> {
    let text = std::fs::read_to_string(path).map_err(|_| Error::NotFound(format!("File not found: {}", path.display())))?;
    let old: OldData = serde_json::from_str(&text).map_err(|_| Error::Invalid("That file isn't an old Tidy todos.json.".into()))?;
    store.tx(|s| {
        let mut out = Imported::default();
        for l in &old.lists {
            if s.find_calendar(&l.name).is_err() {
                s.add_calendar(&l.name, Some(&format!("#{:06X}", l.color_value & 0xFF_FFFF)))?;
                out.calendars += 1;
            }
            let mut roots: Vec<_> = old.tasks.iter().filter(|t| t.list_id == l.id && t.parent_id.is_none() && !t.title.trim().is_empty()).collect();
            // Newest shows first in the unscheduled list, so insert in reverse.
            roots.sort_by_key(|t| -t.sort_order);
            for t in roots {
                let key = format!("legacy:{}", t.id);
                if s.event(&key).is_ok() { out.already_there += 1; continue; }
                let mut subs = vec![];
                collect(&old.tasks, &t.id, 0, &mut subs);
                let p = EventPatch {
                    key: Some(key), title: Some(t.title.clone()), calendar: Some(l.name.clone()),
                    checklist: Some(subs.iter().map(|x| CheckInput::Item(Check { id: x.id.clone(), text: x.title.clone() })).collect()),
                    ..Default::default()
                };
                let e = s.create_event(&p, now)?;
                for x in subs.iter().filter(|x| x.completed && !x.title.trim().is_empty()) { s.set_check(&e.id, "once", &x.id, true)?; }
                if t.completed {
                    s.occ_edit(&e.id, "once", |o| { o.status = "done".into(); o.done_at = Some(crate::time::stamp(now)); })?;
                }
                out.tasks += 1;
            }
        }
        Ok(out)
    })
}

fn collect<'a>(all: &'a [OldTask], parent: &str, depth: usize, out: &mut Vec<&'a OldTask>) {
    if depth > 50 { return; }
    let mut kids: Vec<_> = all.iter().filter(|t| t.parent_id.as_deref() == Some(parent)).collect();
    kids.sort_by_key(|t| t.sort_order);
    for k in kids {
        out.push(k);
        collect(all, &k.id, depth + 1, out);
    }
}
