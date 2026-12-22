//! The one command the frontend calls. Each operation maps onto the core.
use crate::{shell, App};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tidy_core::error::invalid;
use tidy_core::time::*;
use tidy_core::*;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Items { from: String, to: String },
    Unscheduled,
    Overdue,
    Event { r#ref: String },
    Create { patch: EventPatch },
    Update { id: String, patch: EventPatch, scope: String, key: Option<String> },
    Delete { id: String, scope: String, key: Option<String> },
    /// `to` is an instant; the core stores it in the event's own timezone.
    Move { id: String, key: String, to: String, scope: String },
    /// All-day moves carry a plain date.
    MoveDay { id: String, key: String, date: String, scope: String },
    SetStatus { id: String, key: String, status: String },
    Snooze { id: String, key: String, until: String },
    Check { id: String, key: String, item: String, on: bool },
    AddFiles { id: String, paths: Vec<String>, link: bool },
    RemoveFile { id: String, file: String },
    OpenFile { id: String, file: String, reveal: bool },
    OpenLink { url: String },
    Calendars,
    AddCalendar { name: String, color: Option<String> },
    UpdateCalendar { id: String, name: Option<String>, color: Option<String>, hidden: Option<bool> },
    DeleteCalendar { id: String },
    Runs { event: Option<String>, limit: i64 },
    Log { run: String, from: u64 },
    RunNow { id: String, at: Option<String> },
    StopRun { run: String },
    Search { query: String },
    Settings,
    SetTimezone { tz: String },
    SetZones { zones: Vec<String> },
    SetAutostart { on: bool },
    SetCompanion { on: bool },
    SizeCompanion { w: f64, h: f64 },
    OpenMain { r#ref: Option<String> },
    Backup { path: PathBuf, secrets: bool },
    Restore { path: PathBuf },
    Import,
    InstallCli,
}

#[tauri::command(async)]
pub fn api(app: AppHandle, state: State<App>, call: Op) -> std::result::Result<Value, String> {
    handle(&app, &state, call).map_err(|e| e.to_string())
}

fn full(app: &AppHandle, s: &Store, e: &Event, key: &str, now: DateTime<Utc>) -> Result<Value> {
    // Linked files live outside the data folder, so allow previews one by one.
    for a in e.attachments.iter().filter(|a| a.linked) { let _ = app.asset_protocol_scope().allow_file(&a.path); }
    Ok(json!({"event": e.clone().masked(), "item": s.item_at(e, key, now)?}))
}

fn handle(app: &AppHandle, state: &App, op: Op) -> Result<Value> {
    let now = Utc::now();
    let mut guard = state.store.lock().unwrap();
    let s = &mut *guard;
    let changes = !matches!(op, Op::Items { .. } | Op::Unscheduled | Op::Overdue | Op::Event { .. } | Op::OpenFile { .. } | Op::OpenLink { .. } | Op::Calendars
        | Op::Runs { .. } | Op::Log { .. } | Op::RunNow { .. } | Op::Search { .. } | Op::Settings | Op::SizeCompanion { .. } | Op::OpenMain { .. } | Op::Backup { .. } | Op::InstallCli);
    let v = match op {
        Op::Items { from, to } => json!(s.items(parse_stamp(&from)?, parse_stamp(&to)?, now)?),
        Op::Unscheduled => json!(s.unscheduled(now)?),
        Op::Overdue => json!(s.overdue(now)?),
        Op::Event { r#ref } => { let (e, k) = s.resolve(&r#ref, now)?; full(app, s, &e, &k, now)? }
        Op::Create { patch } => { let e = s.create_event(&patch, now)?; let k = s.current_key(&e, now).unwrap_or_else(|_| "once".into()); full(app, s, &e, &k, now)? }
        Op::Update { id, patch, scope, key } => {
            let e = s.update_event(&id, &patch, scope.parse()?, key.as_deref(), now)?;
            let k = s.current_key(&e, now).unwrap_or_else(|_| "once".into());
            full(app, s, &e, &k, now)?
        }
        Op::Delete { id, scope, key } => { s.delete_event(&id, scope.parse()?, key.as_deref(), now)?; Value::Null }
        Op::Move { id, key, to, scope } => {
            let e = s.event(&id)?;
            let to = to_local(parse_stamp(&to)?, e.zone());
            json!(s.move_to(&id, &key, to, scope.parse()?, now)?.masked())
        }
        Op::MoveDay { id, key, date, scope } => json!(s.move_to(&id, &key, parse_local(&date)?, scope.parse()?, now)?.masked()),
        Op::SetStatus { id, key, status } => {
            if !matches!(status.as_str(), "open" | "done" | "skipped") { return invalid("Unknown status."); }
            s.set_status(&id, &key, &status, now)?;
            Value::Null
        }
        Op::Snooze { id, key, until } => { s.snooze(&id, &key, parse_stamp(&until)?)?; Value::Null }
        Op::Check { id, key, item, on } => json!(s.set_check(&id, &key, &item, on)?),
        Op::AddFiles { id, paths, link } => {
            drop(guard);
            // Copying a big video can take a while; use a separate connection so the UI stays responsive.
            let mut own = Store::open(&store::default_home())?;
            let v: Vec<_> = paths.into_iter().map(|path| AttachInput::Full { path, link }).collect();
            own.add_files(&id, &v)?;
            app.emit("changed", ()).ok();
            return Ok(Value::Null);
        }
        Op::RemoveFile { id, file } => { s.remove_file(&id, &file)?; Value::Null }
        Op::OpenFile { id, file, reveal } => {
            let e = s.event(&id)?;
            let a = e.attachments.iter().find(|a| a.id == file).ok_or_else(|| Error::NotFound("That file is no longer attached.".into()))?;
            if !a.exists { return Err(Error::NotFound(format!("{} has been moved or deleted.", a.name))); }
            let r = if reveal { tauri_plugin_opener::reveal_item_in_dir(&a.path) } else { tauri_plugin_opener::open_path(&a.path, None::<&str>) };
            r.map_err(|e| Error::Invalid(e.to_string()))?;
            Value::Null
        }
        Op::OpenLink { url } => {
            if !["http://", "https://", "mailto:"].iter().any(|p| url.to_lowercase().starts_with(p)) { return invalid("Only web and email links can be opened."); }
            tauri_plugin_opener::open_url(&url, None::<&str>).map_err(|e| Error::Invalid(e.to_string()))?;
            Value::Null
        }
        Op::Calendars => json!(s.calendars()?),
        Op::AddCalendar { name, color } => json!(s.add_calendar(&name, color.as_deref())?),
        Op::UpdateCalendar { id, name, color, hidden } => json!(s.update_calendar(&id, name.as_deref(), color.as_deref(), hidden)?),
        Op::DeleteCalendar { id } => json!(s.delete_calendar(&id, true)?),
        Op::Runs { event, limit } => json!(s.runs(event.as_deref(), limit)?),
        Op::Log { run, from } => {
            let r = s.run(&run)?;
            let mut buf = vec![];
            let mut start = from;
            if let Ok(mut f) = std::fs::File::open(&r.log) {
                let len = f.metadata()?.len();
                // Only the last 256 KB is worth showing; the rest stays in the file.
                start = from.max(len.saturating_sub(256 * 1024)).min(len);
                f.seek(SeekFrom::Start(start))?;
                f.take(256 * 1024).read_to_end(&mut buf)?;
            }
            json!({"run": r, "text": String::from_utf8_lossy(&buf), "next": start + buf.len() as u64, "cut": start > from})
        }
        Op::RunNow { id, at } => {
            let e = s.event(&id)?;
            if e.kind != Kind::Job { return invalid("Only jobs can run."); }
            let at = at.as_deref().map(parse_stamp).transpose()?;
            drop(guard);
            if let Some(h) = state.host.lock().unwrap().as_ref() { h.run_now(e.id, at); }
            return Ok(Value::Null);
        }
        Op::StopRun { run } => { s.stop_run(&run)?; Value::Null }
        Op::Search { query } => json!(s.search(&query, now)?),
        Op::Settings => {
            let zones: Value = s.setting("zones")?.and_then(|z| serde_json::from_str(&z).ok()).unwrap_or(json!([]));
            json!({"timezone": s.tz(), "system_timezone": system_tz(), "zones": zones, "companion": s.setting("companion")?.as_deref() == Some("on"),
                "autostart": app.autolaunch().is_enabled().unwrap_or(false), "home": s.home, "old_app": legacy::find(), "cli": cli_state()})
        }
        Op::SetTimezone { tz } => { s.set_setting("timezone", parse_tz(&tz)?.name())?; Value::Null }
        Op::SetZones { zones } => {
            for z in &zones { parse_tz(z)?; }
            s.set_setting("zones", &serde_json::to_string(&zones)?)?;
            Value::Null
        }
        Op::SetAutostart { on } => {
            let a = app.autolaunch();
            (if on { a.enable() } else { a.disable() }).map_err(|e| Error::Invalid(format!("Couldn't change the login item: {e}")))?;
            Value::Null
        }
        Op::SetCompanion { on } => { drop(guard); shell::set_companion(app, on)?; return Ok(Value::Null); }
        Op::SizeCompanion { w, h } => { drop(guard); shell::size_companion(app, w.clamp(80.0, 500.0), h.clamp(80.0, 600.0)); return Ok(Value::Null); }
        Op::OpenMain { r#ref } => { drop(guard); match r#ref { Some(r) => shell::open_event(app, &r), None => shell::show_main(app) }; return Ok(Value::Null); }
        Op::Backup { path, secrets } => json!(backup::create(s, &path, secrets)?),
        Op::Restore { path } => { let (m, p) = backup::restore(s, &path)?; json!({"manifest": m, "previous": p}) }
        Op::Import => {
            let f = legacy::find().ok_or_else(|| Error::NotFound("No data from the old Tidy app was found.".into()))?;
            json!(legacy::import(s, &f, now)?)
        }
        Op::InstallCli => install_cli()?,
    };
    drop(guard);
    if changes {
        app.emit("changed", ()).ok();
        shell::refresh_tray(app);
    }
    Ok(v)
}

fn bundled_cli() -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?.with_file_name(if cfg!(windows) { "tidyctl.exe" } else { "tidyctl" });
    p.is_file().then_some(p)
}

fn cli_state() -> Value {
    let path = runner::LOGIN_PATH.get().cloned().flatten().or_else(|| std::env::var("PATH").ok()).unwrap_or_default();
    let first = |name: &str| std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file());
    let ours = |p: &PathBuf| std::fs::canonicalize(p).ok().zip(bundled_cli().and_then(|b| std::fs::canonicalize(b).ok())).is_some_and(|(a, b)| a == b);
    json!({"bundled": bundled_cli(), "tidy": first("tidy").is_some_and(|p| ours(&p)), "tidyctl": first("tidyctl").is_some_and(|p| ours(&p)), "supported": cfg!(unix)})
}

#[cfg(unix)]
fn install_cli() -> Result<Value> {
    let src = bundled_cli().ok_or_else(|| Error::NotFound("The command line tool isn't included in this build.".into()))?;
    let dir = store::expand_home("~/.local/bin");
    std::fs::create_dir_all(&dir)?;
    for name in ["tidy", "tidyctl"] {
        let link = dir.join(name);
        match link.symlink_metadata() {
            // Replace our own link from an older install, never someone else's program.
            Ok(m) if m.is_symlink() && std::fs::read_link(&link)?.file_name() == src.file_name() => std::fs::remove_file(&link)?,
            Ok(_) => return Err(Error::Conflict(format!("{} already exists and isn't Tidy's. Move it, then try again.", link.display()))),
            Err(_) => {}
        }
        std::os::unix::fs::symlink(&src, &link)?;
    }
    let mut v = cli_state();
    v["dir"] = json!(dir);
    Ok(v)
}

#[cfg(not(unix))]
fn install_cli() -> Result<Value> {
    invalid("Add the folder that contains tidyctl.exe to your PATH.")
}

/// Debug builds only, and only when TIDY_BRIDGE is set: lets a browser drive the real
/// backend during development. Other sites are refused by origin.
#[cfg(debug_assertions)]
pub fn bridge(app: AppHandle) {
    use std::io::{BufRead, BufReader, Write};
    const ORIGIN: &str = "http://localhost:5183";
    if std::env::var_os("TIDY_BRIDGE").is_none() { return; }
    std::thread::spawn(move || {
        let Ok(l) = std::net::TcpListener::bind("127.0.0.1:5184") else { return };
        for mut c in l.incoming().flatten() {
            let app = app.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(c.try_clone().unwrap());
                let (mut len, mut origin, mut line) = (0usize, String::new(), String::new());
                while r.read_line(&mut line).is_ok_and(|n| n > 2) {
                    if let Some((k, v)) = line.split_once(':') {
                        match k.to_lowercase().as_str() { "content-length" => len = v.trim().parse().unwrap_or(0), "origin" => origin = v.trim().into(), _ => {} }
                    }
                    line.clear();
                }
                let mut body = vec![0; len.min(10_000_000)];
                let _ = r.read_exact(&mut body);
                let script = std::str::from_utf8(&body).ok().and_then(|b| b.strip_prefix("eval:")).map(String::from);
                let out = if origin != ORIGIN { Err("Refused.".to_string()) } else if let Some(js) = script {
                    // "eval:companion:..." targets the companion; anything else the main window.
                    let (label, js) = js.strip_prefix("companion:").map(|j| ("companion", j)).unwrap_or(("main", &js));
                    let (tx, rx) = std::sync::mpsc::channel();
                    app.get_webview_window(label).ok_or("No window.".to_string())
                        .and_then(|w| w.eval_with_callback(js, move |r| { let _ = tx.send(r); }).map_err(|e| e.to_string()))
                        .and_then(|_| rx.recv_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())).map(|r| json!(r))
                } else {
                    serde_json::from_slice::<Op>(&body).map_err(|e| e.to_string()).and_then(|op| handle(&app, &app.state::<App>(), op).map_err(|e| e.to_string()))
                };
                let (code, v) = match out { Ok(v) => ("200 OK", v), Err(e) => ("400 Bad Request", json!(e)) };
                let v = v.to_string();
                let _ = write!(c, "HTTP/1.1 {code}\r\nAccess-Control-Allow-Origin: {ORIGIN}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{v}", v.len());
            });
        }
    });
}
