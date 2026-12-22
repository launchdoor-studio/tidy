//! Runs a job's script: one process group per attempt, output straight to a log file.
use crate::error::{Error, Result};
use crate::model::*;
use crate::store::{expand_home, new_id, Store};
use crate::time::*;
use chrono::{DateTime, Utc};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const MAX_LOG: u64 = 200 * 1024 * 1024;
const KEEP_RUNS: i64 = 200;

/// Identifies a process that runs jobs. The file lock is released by the OS even on a
/// crash, which is how other processes learn that its runs were interrupted.
pub struct Owner {
    pub id: String,
    path: PathBuf,
    _lock: File,
}

impl Owner {
    pub fn new(home: &Path) -> Result<Owner> {
        let id = new_id();
        let path = home.join("locks").join(format!("{id}.lock"));
        let lock = File::create(&path)?;
        lock.lock()?;
        Ok(Owner { id, path, _lock: lock })
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn owner_alive(home: &Path, id: &str) -> bool {
    let path = home.join("locks").join(format!("{id}.lock"));
    match File::open(&path) {
        Ok(f) => match f.try_lock() {
            Ok(()) => { let _ = std::fs::remove_file(&path); false }
            Err(_) => true,
        },
        Err(_) => false,
    }
}

/// Marks runs whose process died as interrupted. They are never retried: the script
/// may already have done its work.
pub fn recover(store: &mut Store, now: DateTime<Utc>) -> Result<usize> {
    let rows: Vec<(String, String, String, String)> = store.conn
        .prepare("SELECT r.id, r.owner, r.event_id, e.title FROM runs r JOIN events e ON e.id = r.event_id WHERE r.status = 'running'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut n = 0;
    for (id, owner, event, title) in rows {
        if owner_alive(&store.home, &owner) { continue; }
        let msg = "Tidy stopped while this was running. Check whether it finished before running it again.";
        n += store.conn.execute("UPDATE runs SET status = 'interrupted', finished_at = ?2, error = ?3 WHERE id = ?1 AND status = 'running'", [&id, &stamp(now), msg])?;
        store.notice("job_failed", Some(&event), None, &title, msg, Some(&format!("run:{id}")), now)?;
    }
    Ok(n)
}

pub static LOGIN_PATH: OnceLock<Option<String>> = OnceLock::new();

/// Apps started from the Dock get a bare PATH, so ask the login shell for the real one.
pub fn load_login_path() {
    LOGIN_PATH.get_or_init(|| {
        if cfg!(windows) { return None; }
        let shell = std::env::var("SHELL").ok()?;
        let mut child = Command::new(shell).args(["-l", "-i", "-c", "printf '__TIDY__%s__TIDY__' \"$(printenv PATH)\""])
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let start = Instant::now();
        while child.try_wait().ok()?.is_none() {
            if start.elapsed() > Duration::from_secs(8) { let _ = child.kill(); let _ = child.wait(); return None; }
            std::thread::sleep(Duration::from_millis(30));
        }
        let out = child.wait_with_output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        text.split("__TIDY__").nth(1).filter(|p| p.contains('/')).map(String::from)
    });
}

fn interpreter(path: &Path) -> Option<Vec<String>> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    let win = cfg!(windows);
    let v: &[&str] = match ext.as_str() {
        "py" => if win { &["python"] } else { &["python3"] },
        "sh" | "bash" => &["bash"],
        "zsh" => &["zsh"],
        "fish" => &["fish"],
        "ps1" => if win { &["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File"] } else { &["pwsh", "-NoProfile", "-File"] },
        "js" | "mjs" | "cjs" | "ts" | "mts" => &["node"],
        "rb" => &["ruby"],
        "php" => &["php"],
        _ => return None,
    };
    Some(v.iter().map(|s| s.to_string()).collect())
}

/// The full command line for a job, interpreter first.
pub fn command_line(j: &Job) -> Vec<String> {
    let path = expand_home(&j.run);
    let mut line = match &j.with {
        Some(w) if expand_home(w).is_file() => vec![expand_home(w).to_string_lossy().into()],
        Some(w) => w.split_whitespace().map(String::from).collect(),
        None if path.is_file() => interpreter(&path).unwrap_or_default(),
        None => vec![],
    };
    line.push(if path.is_absolute() { path.to_string_lossy().into() } else { j.run.clone() });
    line.extend(j.args.iter().cloned());
    line
}

fn spawn(e: &Event, j: &Job, at: Option<DateTime<Utc>>, run_id: &str, log: &File) -> std::result::Result<Child, String> {
    if let Some((k, _)) = j.env.iter().find(|(_, v)| v.is_none()) {
        return Err(format!("The environment variable {k} has no value. Set it again; backups leave secrets out."));
    }
    let line = command_line(j);
    let path = expand_home(&j.run);
    let cwd = match &j.cwd {
        Some(c) => expand_home(c),
        None if path.is_absolute() => path.parent().map(PathBuf::from).unwrap_or_default(),
        None => dirs::home_dir().unwrap_or_default(),
    };
    if !cwd.is_dir() { return Err(format!("The working folder {} doesn't exist.", cwd.display())); }
    if path.is_absolute() && !path.exists() { return Err(format!("The script {} doesn't exist.", path.display())); }
    let mut c = Command::new(&line[0]);
    c.args(&line[1..]).current_dir(cwd).stdin(Stdio::null());
    c.stdout(log.try_clone().map_err(|e| e.to_string())?).stderr(log.try_clone().map_err(|e| e.to_string())?);
    if let Some(Some(p)) = LOGIN_PATH.get() { c.env("PATH", p); }
    // Python buffers output to files, which would leave the live log empty until exit.
    c.env("PYTHONUNBUFFERED", "1");
    c.env("TIDY_EVENT_ID", &e.id).env("TIDY_EVENT_TITLE", &e.title).env("TIDY_RUN_ID", run_id);
    c.env("TIDY_ATTACHMENTS", e.attachments.iter().map(|a| a.path.as_str()).collect::<Vec<_>>().join("\n"));
    if let Some(at) = at { c.env("TIDY_SCHEDULED_FOR", stamp(at)); }
    for (k, v) in &j.env { c.env(k, v.as_deref().unwrap_or_default()); }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c.spawn().map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => format!("Couldn't find \"{}\". Is it installed and on your PATH?", line[0]),
        std::io::ErrorKind::PermissionDenied => format!("\"{}\" isn't executable. Run chmod +x on it, or choose a program to run it with.", line[0]),
        _ => format!("Couldn't start \"{}\": {err}", line[0]),
    })
}

fn kill(child: &mut Child) {
    #[cfg(unix)]
    {
        let group = child.id() as i32;
        unsafe { libc::killpg(group, libc::SIGTERM) };
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(4) {
            if matches!(child.try_wait(), Ok(Some(_))) { break; }
            std::thread::sleep(Duration::from_millis(50));
        }
        // Also catches children that outlived the script itself.
        unsafe { libc::killpg(group, libc::SIGKILL) };
    }
    #[cfg(windows)]
    let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = child.kill();
    let _ = child.wait();
}

enum End {
    Exit(ExitStatus),
    Stopped(&'static str, String),
}

fn wait(store: &Store, run_id: &str, child: &mut Child, j: &Job, log: &File, shutdown: &AtomicBool) -> End {
    let start = Instant::now();
    let mut poll = Instant::now();
    let mut nap = 5;
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return End::Exit(s),
            Ok(None) => {}
            Err(e) => { kill(child); return End::Stopped("failed", e.to_string()); }
        }
        if shutdown.load(Ordering::SeqCst) {
            kill(child);
            return End::Stopped("interrupted", "Tidy quit while this was running.".into());
        }
        if j.timeout > 0 && start.elapsed() >= Duration::from_secs(j.timeout as u64) {
            kill(child);
            return End::Stopped("timeout", format!("Stopped after running longer than {}s.", j.timeout));
        }
        if poll.elapsed() > Duration::from_millis(400) {
            poll = Instant::now();
            // A deleted event takes its run row with it, which also means stop.
            let stop = store.conn.query_row("SELECT stop FROM runs WHERE id = ?1", [run_id], |r| r.get::<_, bool>(0));
            if matches!(stop, Ok(true) | Err(rusqlite::Error::QueryReturnedNoRows)) {
                kill(child);
                return End::Stopped("stopped", "Stopped by you.".into());
            }
            if log.metadata().is_ok_and(|m| m.len() > MAX_LOG) {
                kill(child);
                return End::Stopped("failed", "Stopped because it wrote more than 200 MB of output.".into());
            }
        }
        std::thread::sleep(Duration::from_millis(nap));
        nap = (nap * 2).min(100);
    }
}

fn insert(store: &Store, id: &str, event: &str, at: Option<DateTime<Utc>>, trigger: &str, attempt: u32, owner: &str) -> Result<()> {
    store.conn.execute(
        "INSERT INTO runs (id, event_id, scheduled_for, trigger, attempt, status, started_at, owner) VALUES (?1,?2,?3,?4,?5,'running',?6,?7)",
        rusqlite::params![id, event, at.map(stamp), trigger, attempt, stamp(Utc::now()), owner])?;
    Ok(())
}

/// Runs a job to completion, including retries. `claimed` is a run row the scheduler
/// already inserted. Blocks; call it from its own thread.
pub fn execute(store: &mut Store, owner: &Owner, event: &str, at: Option<DateTime<Utc>>, claimed: Option<String>, shutdown: &Arc<AtomicBool>, on_start: &mut dyn FnMut(&Run)) -> Result<Run> {
    let e = store.event(event)?;
    let j = e.job.clone().ok_or_else(|| Error::Invalid(format!("\"{}\" is a manual task, so there's nothing to run.", e.title)))?;
    let trigger = if claimed.is_some() { "schedule" } else { "manual" };
    let mut claimed = claimed;
    let mut attempt = 1;
    loop {
        let id = match claimed.take() {
            Some(id) => id,
            None => { let id = new_id(); insert(store, &id, &e.id, at, trigger, attempt, &owner.id)?; id }
        };
        let path = store.log_path(&id);
        let end = match File::options().create(true).append(true).open(&path) {
            Err(err) => End::Stopped("failed", format!("Couldn't create the log file: {err}")),
            Ok(log) => {
                on_start(&store.run(&id)?);
                match spawn(&e, &j, at, &id, &log) {
                    Ok(mut child) => wait(store, &id, &mut child, &j, &log, shutdown),
                    Err(msg) => End::Stopped("failed", msg),
                }
            }
        };
        let (status, code, error) = match end {
            End::Exit(s) if s.success() => ("success", Some(0), None),
            End::Exit(s) => match s.code() {
                Some(c) => ("failed", Some(c), Some(format!("Exited with code {c}."))),
                None => ("failed", None, Some("Ended by a signal.".to_string())),
            },
            End::Stopped(s, msg) => (s, None, Some(msg)),
        };
        let now = Utc::now();
        store.conn.execute("UPDATE runs SET status = ?2, exit_code = ?3, error = ?4, finished_at = ?5 WHERE id = ?1",
            rusqlite::params![id, status, code, error, stamp(now)])?;
        let Ok(run) = store.run(&id) else {
            let _ = std::fs::remove_file(&path);
            return Err(Error::NotFound("The event was deleted while its job was running.".into()));
        };
        let retry = matches!(status, "failed" | "timeout") && attempt <= j.retries;
        if retry {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(j.retry_delay as u64) && !shutdown.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(100));
            }
            if !shutdown.load(Ordering::SeqCst) && store.event(&e.id).is_ok() { attempt += 1; continue; }
        }
        let tries = if attempt > 1 { format!(" Tried {attempt} times.") } else { String::new() };
        match status {
            "success" if j.notify_success => { store.notice("job_ok", Some(&e.id), None, &e.title, &format!("Finished.{tries}"), Some(&format!("run:{id}")), now)?; }
            "failed" | "timeout" if j.notify_failure => {
                let why = run.error.clone().unwrap_or_default();
                store.notice("job_failed", Some(&e.id), None, &e.title, &format!("{why}{tries}"), Some(&format!("run:{id}")), now)?;
            }
            _ => {}
        }
        prune(store, &e.id)?;
        return Ok(run);
    }
}

fn prune(store: &Store, event: &str) -> Result<()> {
    let old: Vec<String> = store.conn.prepare("SELECT id FROM runs WHERE event_id = ?1 AND status != 'running' ORDER BY started_at DESC LIMIT -1 OFFSET ?2")?
        .query_map(rusqlite::params![event, KEEP_RUNS], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for id in old {
        let _ = std::fs::remove_file(store.log_path(&id));
        store.conn.execute("DELETE FROM runs WHERE id = ?1", [&id])?;
    }
    Ok(())
}
