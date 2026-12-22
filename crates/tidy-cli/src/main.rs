use chrono::{DateTime, Duration, Utc};
use clap::{Args, Parser, Subcommand};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Seek, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tidy_core::error::invalid;
use tidy_core::host::{scheduler_running, Host, Signal};
use tidy_core::runner::{self, Owner};
use tidy_core::time::*;
use tidy_core::*;

/// A calendar that can execute things. Run `tidy guide` for instructions an agent can follow.
#[derive(Parser)]
#[command(name = "tidy", version, propagate_version = true)]
struct Cli {
    /// Print machine-readable JSON.
    #[arg(long, global = true)]
    json: bool,
    /// Data folder, if not the default.
    #[arg(long, global = true, env = "TIDY_HOME", hide_env_values = true)]
    home: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args, Default)]
struct Common {
    /// Calendar name or id.
    #[arg(long, short = 'c')]
    calendar: Option<String>,
    /// When it starts, like "2026-12-24 18:00", "tomorrow 9am" or "in 2h".
    #[arg(long)]
    at: Option<String>,
    /// Timezone, like Asia/Kolkata.
    #[arg(long)]
    tz: Option<String>,
    /// How long it takes, like 30m.
    #[arg(long)]
    duration: Option<String>,
    /// daily, weekdays, weekly, monthly, yearly, "every 2h", "mon,thu" or an RRULE.
    #[arg(long)]
    repeat: Option<String>,
    /// Last day of the repeat, like 2026-12-31.
    #[arg(long, requires = "repeat")]
    until: Option<String>,
    /// How many times it happens in total.
    #[arg(long, requires = "repeat", conflicts_with = "until")]
    count: Option<u32>,
    /// Notes in Markdown. @file reads a file, @- reads standard input.
    #[arg(long)]
    notes: Option<String>,
    /// Attach a file by copying it in. Repeatable.
    #[arg(long, value_name = "FILE")]
    attach: Vec<String>,
    /// Attach a file by reference, without copying. Repeatable.
    #[arg(long, value_name = "FILE")]
    attach_link: Vec<String>,
    /// Text to copy, as label=text or label=@file. Repeatable.
    #[arg(long, value_name = "LABEL=TEXT")]
    copy: Vec<String>,
    /// Link, as URL or label=URL. Repeatable.
    #[arg(long, value_name = "[LABEL=]URL")]
    link: Vec<String>,
    /// Checklist item. Repeatable.
    #[arg(long, value_name = "TEXT")]
    check: Vec<String>,
    /// Your own stable name for this event.
    #[arg(long)]
    key: Option<String>,
    /// Show the result without saving it.
    #[arg(long)]
    dry_run: bool,
}

#[derive(Args, Default)]
struct JobArgs {
    /// Program to run it with, like "python3" or "uv run". Chosen by file type if left out.
    #[arg(long)]
    with: Option<String>,
    /// Working folder. Defaults to the script's folder.
    #[arg(long)]
    cwd: Option<String>,
    /// NAME=value, or NAME to take it from the current environment. Repeatable.
    #[arg(long, value_name = "NAME[=VALUE]")]
    env: Vec<String>,
    /// Read variables from a .env file.
    #[arg(long, value_name = "FILE")]
    env_file: Option<PathBuf>,
    /// Stop it after this long. 0 means never. [default: 1h]
    #[arg(long)]
    timeout: Option<String>,
    /// Extra tries after a failure. [default: 0]
    #[arg(long)]
    retries: Option<u32>,
    /// Wait between tries. [default: 30s]
    #[arg(long)]
    retry_delay: Option<String>,
    /// run (once, within --grace), skip, or always. [default: run]
    #[arg(long, value_parser = ["run", "skip", "always"])]
    if_missed: Option<String>,
    /// How late a missed job may still run. [default: 1h]
    #[arg(long)]
    grace: Option<String>,
    /// Which results notify you. [default: all]
    #[arg(long, value_parser = ["all", "failure", "none"])]
    notify: Option<String>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Add a task for you to do.
    Add {
        title: String,
        /// Lasts all day.
        #[arg(long)]
        all_day: bool,
        /// Remind this long before the start; 0 means at the start. Repeatable. [default: 0]
        #[arg(long)]
        remind: Vec<String>,
        /// Don't remind at all.
        #[arg(long, conflicts_with = "remind")]
        no_remind: bool,
        #[command(flatten)]
        common: Common,
    },
    /// Add a script for Tidy to run.
    Job {
        title: String,
        /// Script or program to run.
        #[arg(long)]
        run: String,
        #[command(flatten)]
        common: Common,
        #[command(flatten)]
        job: JobArgs,
        /// Arguments for the script, after --.
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Change an event. List options add to what's there.
    Edit {
        event: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, conflicts_with = "timed")]
        all_day: bool,
        /// Turn an all-day task back into a timed one.
        #[arg(long)]
        timed: bool,
        /// Replaces the reminders. Repeatable.
        #[arg(long)]
        remind: Vec<String>,
        #[arg(long, conflicts_with = "remind")]
        no_remind: bool,
        #[command(flatten)]
        common: Common,
        /// Take it off the calendar but keep it.
        #[arg(long, conflicts_with = "at")]
        unschedule: bool,
        #[arg(long, conflicts_with = "repeat")]
        no_repeat: bool,
        /// Remove an attachment by name or id. Repeatable.
        #[arg(long, value_name = "NAME")]
        remove_file: Vec<String>,
        /// Remove a checklist item by its text. Repeatable.
        #[arg(long, value_name = "TEXT")]
        remove_check: Vec<String>,
        /// Remove copyable text by label. Repeatable.
        #[arg(long, value_name = "LABEL")]
        remove_copy: Vec<String>,
        /// Remove a link by label or URL. Repeatable.
        #[arg(long, value_name = "LABEL")]
        remove_link: Vec<String>,
        /// New script. Turns a task into a job.
        #[arg(long)]
        run: Option<String>,
        #[command(flatten)]
        job: JobArgs,
        /// Remove an environment variable. Repeatable.
        #[arg(long, value_name = "NAME")]
        remove_env: Vec<String>,
        /// For repeating events: all, or following (from the occurrence given as id@time).
        #[arg(long, default_value = "all", value_parser = ["all", "following"])]
        scope: String,
        /// New arguments for the script, after --.
        #[arg(last = true)]
        args: Option<Vec<String>>,
    },
    /// List what's coming up, with anything overdue first.
    #[command(visible_alias = "ls")]
    List {
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        #[arg(long, short = 'c')]
        calendar: Option<String>,
        /// upcoming, snoozed, overdue, done, skipped, paused, running, succeeded, failed, missed, interrupted.
        #[arg(long, value_delimiter = ',')]
        status: Vec<String>,
        /// manual or job.
        #[arg(long, value_parser = ["manual", "job"])]
        kind: Option<String>,
        /// Only things without a date.
        #[arg(long, conflicts_with_all = ["from", "to"])]
        unscheduled: bool,
    },
    /// Show everything about one event.
    Show { event: String },
    /// Find events by any text in them.
    Search { query: Vec<String> },
    /// Move an event or one occurrence to another time.
    Move {
        event: String,
        to: String,
        #[arg(long, default_value = "this", value_parser = ["this", "following", "all"])]
        scope: String,
    },
    /// Mark a task as done.
    Done { event: String },
    /// Reopen something done or skipped.
    Undo { event: String },
    /// Skip an occurrence.
    Skip { event: String },
    /// Remind again later, like 15m, or at a time.
    Snooze { event: String, until: String },
    /// Tick a checklist item by its text or number.
    Check {
        event: String,
        item: String,
        /// Untick it instead.
        #[arg(long)]
        off: bool,
    },
    /// Pause a job or a task's reminders.
    Pause { event: String },
    /// Resume after a pause.
    Resume { event: String },
    /// Delete an event.
    Rm {
        event: String,
        /// Required for repeating events.
        #[arg(long, value_parser = ["this", "following", "all"])]
        scope: Option<String>,
    },
    /// Run a job now and stream its output.
    Run { event: String },
    /// Past runs, newest first.
    Runs {
        event: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: i64,
    },
    /// Output of a run, or of an event's latest run.
    Logs {
        run: String,
        /// Keep printing until the run ends.
        #[arg(long, short)]
        follow: bool,
    },
    /// Stop a run in progress.
    Stop { run: String },
    /// Manage calendars.
    #[command(subcommand)]
    Calendar(CalCmd),
    /// Create or update many events from a JSON file. - reads standard input.
    Apply {
        file: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Save everything to one file.
    Backup {
        file: PathBuf,
        /// Include the values of jobs' environment variables.
        #[arg(long)]
        include_secrets: bool,
    },
    /// Replace everything with a backup. The current data is saved first.
    Restore {
        file: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    /// Import lists from the old Tidy todo app.
    Import { file: Option<PathBuf> },
    /// Show or change a setting. Without a value, prints it.
    Config {
        #[arg(value_parser = ["timezone"])]
        name: String,
        value: Option<String>,
    },
    /// Check that the scheduler is running and what's next.
    Status,
    /// Run the scheduler without the app.
    Daemon,
    /// Print instructions for scripts and AI agents.
    Guide,
}

#[derive(Subcommand)]
enum CalCmd {
    #[command(visible_alias = "ls")]
    List,
    Add {
        name: String,
        #[arg(long)]
        color: Option<String>,
    },
    Edit {
        calendar: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        color: Option<String>,
    },
    Rm {
        calendar: String,
        /// Also delete the events in it.
        #[arg(long)]
        force: bool,
    },
}

struct Out {
    json: bool,
}

impl Out {
    fn done(&self, value: Value, text: impl FnOnce() -> String) {
        let s = if self.json {
            let mut v = json!({"ok": true});
            if let (Some(a), Value::Object(b)) = (v.as_object_mut(), value) { a.extend(b); }
            serde_json::to_string_pretty(&v).unwrap()
        } else { text() };
        // A closed pipe (tidy list | head) isn't an error.
        let _ = writeln!(std::io::stdout(), "{}", s.trim_end());
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let wants_json = args.iter().take_while(|a| *a != "--").any(|a| a == "--json");
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) if wants_json && e.use_stderr() => {
            println!("{}", json!({"ok": false, "error": {"code": "usage", "message": e.to_string().trim()}}));
            std::process::exit(2);
        }
        Err(e) => e.exit(),
    };
    let json = cli.json;
    match run(cli) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            if json { println!("{}", json!({"ok": false, "error": {"code": e.code(), "message": e.to_string()}})); }
            else { eprintln!("error: {e}"); }
            std::process::exit(match e.code() { "invalid" => 2, "not_found" => 3, "conflict" => 4, _ => 1 });
        }
    }
}

fn text_arg(s: &str) -> Result<String> {
    Ok(match s.strip_prefix('@') {
        Some("-") => {
            let mut b = String::new();
            std::io::stdin().read_to_string(&mut b)?;
            b.trim_end().to_string()
        }
        Some(f) => std::fs::read_to_string(store::expand_home(f)).map_err(|e| Error::NotFound(format!("Couldn't read {f}: {e}")))?.trim_end().to_string(),
        None => s.to_string(),
    })
}

fn abs(p: &str) -> Result<String> {
    Ok(std::path::absolute(store::expand_home(p))?.to_string_lossy().into())
}

fn snippets(v: &[String]) -> Result<Vec<Snippet>> {
    v.iter().map(|s| {
        let (label, text) = s.split_once('=').ok_or_else(|| Error::Invalid(format!("--copy needs label=text, got \"{s}\".")))?;
        Ok(Snippet { label: label.trim().into(), text: text_arg(text)? })
    }).collect()
}

fn links(v: &[String]) -> Vec<Link> {
    v.iter().map(|s| match s.split_once('=') {
        // "https://x.com/?a=b" has an "=" but no label.
        Some((l, u)) if !l.contains(':') => Link { label: l.trim().into(), url: u.trim().into() },
        _ => Link { label: String::new(), url: s.trim().into() },
    }).collect()
}

fn repeat_rule(c: &Common, tz: &str) -> Result<Option<String>> {
    let Some(r) = &c.repeat else { return Ok(None) };
    let mut rule = recur::normalize(r)?;
    if let Some(n) = c.count { rule += &format!(";COUNT={n}"); }
    if let Some(u) = &c.until {
        let day = parse_when(u, parse_tz(tz)?, Utc::now())?;
        rule += &format!(";UNTIL={}", day.format("%Y%m%d"));
    }
    Ok(Some(rule))
}

/// Fields that mean the same for add, job and edit.
fn common_patch(c: &Common, tz: &str) -> Result<EventPatch> {
    Ok(EventPatch {
        key: c.key.clone(), calendar: c.calendar.clone(), at: c.at.clone().map(Some), tz: c.tz.clone(),
        duration: c.duration.clone().map(Dur::Text), repeat: repeat_rule(c, tz)?.map(Some),
        notes: c.notes.as_deref().map(text_arg).transpose()?, ..Default::default()
    })
}

fn files(c: &Common) -> Result<Vec<AttachInput>> {
    let mut v = vec![];
    for f in &c.attach { v.push(AttachInput::Path(abs(f)?)); }
    for f in &c.attach_link { v.push(AttachInput::Full { path: abs(f)?, link: true }); }
    Ok(v)
}

fn reminders(v: &[String], none: bool) -> Option<Vec<Dur>> {
    if none { Some(vec![]) } else if v.is_empty() { None } else { Some(v.iter().cloned().map(Dur::Text).collect()) }
}

fn read_env(j: &JobArgs) -> Result<BTreeMap<String, Option<String>>> {
    let mut env = BTreeMap::new();
    if let Some(f) = &j.env_file {
        let text = std::fs::read_to_string(f).map_err(|e| Error::NotFound(format!("Couldn't read {}: {e}", f.display())))?;
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (k, v) = line.trim_start_matches("export ").split_once('=')
                .ok_or_else(|| Error::Invalid(format!("Couldn't read a line in {}. Each line needs NAME=value.", f.display())))?;
            let v = v.trim();
            let quoted = v.len() >= 2 && (v.starts_with('"') && v.ends_with('"') || v.starts_with('\'') && v.ends_with('\''));
            env.insert(k.trim().to_string(), Some(if quoted { v[1..v.len() - 1].to_string() } else { v.to_string() }));
        }
    }
    for e in &j.env {
        let (k, v) = match e.split_once('=') {
            Some((k, v)) => (k.to_string(), v.to_string()),
            None => (e.clone(), std::env::var(e).map_err(|_| Error::Invalid(format!("{e} isn't set in the current environment.")))?),
        };
        env.insert(k, Some(v));
    }
    Ok(env)
}

fn job_patch(run: Option<String>, j: &JobArgs, args: Option<Vec<String>>) -> Result<JobPatch> {
    let dur = |s: &Option<String>| s.clone().map(Dur::Text);
    Ok(JobPatch {
        run, with: j.with.clone().map(Some), args, env: None, cwd: j.cwd.as_deref().map(abs).transpose()?.map(Some),
        timeout: dur(&j.timeout), retries: j.retries, retry_delay: dur(&j.retry_delay), grace: dur(&j.grace),
        if_missed: j.if_missed.as_deref().map(|m| match m { "skip" => IfMissed::Skip, "always" => IfMissed::Always, _ => IfMissed::Run }),
        notify_success: j.notify.as_deref().map(|n| n == "all"), notify_failure: j.notify.as_deref().map(|n| n != "none"),
    })
}

/// Things that are probably not what was meant, reported without failing.
fn warnings(s: &Store, e: &Event, now: DateTime<Utc>) -> Vec<String> {
    let mut w = vec![];
    if let Some(start) = e.local_start() {
        let past = to_utc(start, e.zone()) < now;
        if past && e.repeat.is_none() {
            w.push(if e.kind == Kind::Job { "That time has passed, so the job won't run on its own." } else { "That time has passed." }.to_string());
        }
        if e.repeat.is_some() && occur::next_after(e, &[], now).is_none() { w.push("The repeat has no occurrences left.".into()); }
        if (!past || e.repeat.is_some()) && !scheduler_running(&s.home) {
            w.push("Nothing is running the schedule. Open the Tidy app or start `tidy daemon`.".into());
        }
    }
    w
}

fn event_json(s: &Store, e: &Event, now: DateTime<Utc>) -> Result<Value> {
    let item = s.item_at(e, &s.current_key(e, now).unwrap_or_else(|_| "once".into()), now)?;
    let next = if e.start.is_some() { occur::next_after(e, &s.occs(&e.id)?, now).map(|x| stamp(x.1)) } else { None };
    Ok(json!({"event": e.clone().masked(), "current": item, "next_start": next}))
}

fn saved(out: &Out, s: &Store, e: &Event, verb: &str, dry: bool, now: DateTime<Utc>) -> Result<()> {
    let w = warnings(s, e, now);
    let mut v = event_json(s, e, now)?;
    v["warnings"] = json!(w);
    v["dry_run"] = json!(dry);
    out.done(v, || format!("{}{verb} {}", if dry { "Dry run, nothing saved. " } else { "" }, line_of(e)));
    if !out.json { for x in w { eprintln!("note: {x}"); } }
    Ok(())
}

fn line_of(e: &Event) -> String {
    let when = match (&e.start, e.all_day) {
        (Some(s), true) => s[..10].to_string(),
        (Some(s), false) => format!("{} {} {}", &s[..10], &s[11..16], e.tz),
        _ => "unscheduled".into(),
    };
    format!("{}  {}  {when}  {}{}", e.id, e.title, e.calendar, e.repeat.as_ref().map(|r| format!("  {r}")).unwrap_or_default())
}

/// Runs a change in a transaction that is rolled back for --dry-run.
fn change(s: &mut Store, dry: bool, f: impl FnOnce(&mut Store) -> Result<Event>) -> Result<Event> {
    if !dry { return f(s); }
    let mut kept = None;
    let r = s.tx(|s| { kept = Some(f(s)?); invalid::<()>("dry run") });
    match kept { Some(e) => Ok(e), None => Err(r.unwrap_err()) }
}

fn print_items(items: &[Item], tz: Tz) -> String {
    if items.is_empty() { return "Nothing here.".into(); }
    let mut out = String::new();
    let mut day = String::new();
    let mut seen = std::collections::HashSet::new();
    for i in items {
        let local = i.start.as_deref().and_then(|s| parse_stamp(s).ok()).map(|a| to_local(a, tz));
        let d = match (i.all_day, &i.local, local) {
            (true, Some(l), _) => parse_local(l).map(|l| l.format("%A %-d %B %Y").to_string()).unwrap_or_default(),
            (_, _, Some(l)) => l.format("%A %-d %B %Y").to_string(),
            _ => "Unscheduled".into(),
        };
        if d != day { out += &format!("{}{d}\n", if day.is_empty() { "" } else { "\n" }); day = d; }
        // A job that runs every few minutes gets one line per day.
        let same = items.iter().filter(|o| o.event_id == i.event_id && o.local.as_ref().map(|l| &l[..10]) == i.local.as_ref().map(|l| &l[..10])).count();
        if same > 6 {
            if seen.insert((i.event_id.clone(), i.local.as_ref().map(|l| l[..10].to_string()))) {
                out += &format!("  {:<7}  job   {:<11}  {}  [{}]  {}\n", "", format!("{same} runs"), i.title, i.calendar, i.event_id);
            }
            continue;
        }
        let time = if i.all_day { "all day".into() } else { local.map(|l| l.format("%H:%M").to_string()).unwrap_or_default() };
        let kind = if i.kind == Kind::Job { "job " } else { "task" };
        let status = serde_json::to_value(i.status).unwrap().as_str().unwrap().to_string();
        out += &format!("  {time:<7}  {kind}  {status:<11}  {}  [{}]  {}\n", i.title, i.calendar, i.r#ref);
    }
    out
}

fn show(e: &Event, i: &Item, s: &Store) -> String {
    let mut o = format!("{}\n  {}\n  status: {}\n", e.title, line_of(e), serde_json::to_value(i.status).unwrap().as_str().unwrap());
    if let Some(k) = &e.key { o += &format!("  key: {k}\n"); }
    if !e.enabled { o += "  paused\n"; }
    if !e.notes.is_empty() { o += &format!("\n{}\n", e.notes); }
    if let Some(j) = &e.job {
        o += &format!("\nRuns: {}\n  timeout {}s, {} retries, if missed: {}\n", runner::command_line(j).join(" "), j.timeout, j.retries, serde_json::to_value(j.if_missed).unwrap().as_str().unwrap());
        if !j.env.is_empty() { o += &format!("  env: {} (values hidden)\n", j.env.keys().cloned().collect::<Vec<_>>().join(", ")); }
        for r in s.runs(Some(&e.id), 5).unwrap_or_default() { o += &run_line(&r); }
    }
    if !e.checklist.is_empty() { o += "\nChecklist\n"; }
    for (n, c) in e.checklist.iter().enumerate() { o += &format!("  {}. [{}] {}\n", n + 1, if i.checked.contains(&c.id) { "x" } else { " " }, c.text); }
    if !e.attachments.is_empty() { o += "\nFiles\n"; }
    for a in &e.attachments { o += &format!("  {}{}  {}\n", a.name, if a.exists { "" } else { " (missing)" }, a.path); }
    for c in &e.copy { o += &format!("\nCopy: {}\n{}\n", c.label, c.text); }
    if !e.links.is_empty() { o += "\nLinks\n"; }
    for l in &e.links { o += &format!("  {} {}\n", l.label, l.url); }
    o
}

fn run_line(r: &Run) -> String {
    format!("  {}  {}  {:<11}  {}  {}\n", r.id, &r.started_at[..19].replace('T', " "), r.status, r.title, r.error.as_deref().unwrap_or(""))
}

fn run(cli: Cli) -> Result<i32> {
    let out = Out { json: cli.json };
    if let Cmd::Guide = cli.cmd {
        if cli.json { out.done(json!({"guide": include_str!("guide.md")}), String::new); } else { let _ = write!(std::io::stdout(), "{}", include_str!("guide.md")); }
        return Ok(0);
    }
    let home = match &cli.home { Some(h) => std::path::absolute(h)?, None => store::default_home() };
    let mut s = Store::open(&home)?;
    let now = Utc::now();
    let tzname = s.tz();
    let tz = parse_tz(&tzname)?;
    match cli.cmd {
        Cmd::Guide => unreachable!(),
        Cmd::Add { title, all_day, remind, no_remind, common } => {
            let mut p = common_patch(&common, common.tz.as_deref().unwrap_or(&tzname))?;
            p.title = Some(title);
            p.all_day = Some(all_day);
            p.remind = reminders(&remind, no_remind);
            fill_new(&mut p, &common)?;
            let e = change(&mut s, common.dry_run, |s| s.create_event(&p, now))?;
            saved(&out, &s, &e, "Added", common.dry_run, now)?;
        }
        Cmd::Job { title, run, common, job, args } => {
            let mut p = common_patch(&common, common.tz.as_deref().unwrap_or(&tzname))?;
            p.title = Some(title);
            let mut j = job_patch(Some(run), &job, Some(args))?;
            j.env = Some(read_env(&job)?);
            p.job = Some(Some(j));
            fill_new(&mut p, &common)?;
            let e = change(&mut s, common.dry_run, |s| s.create_event(&p, now))?;
            saved(&out, &s, &e, "Added", common.dry_run, now)?;
        }
        Cmd::Edit { event, title, all_day, timed, remind, no_remind, common, unschedule, no_repeat, remove_file, remove_check, remove_copy, remove_link, run, job, remove_env, scope, args } => {
            let (e, key) = s.resolve(&event, now)?;
            let mut p = common_patch(&common, common.tz.as_deref().unwrap_or(&e.tz))?;
            p.title = title;
            if all_day { p.all_day = Some(true); }
            if timed { p.all_day = Some(false); }
            if unschedule { p.at = Some(None); }
            if no_repeat { p.repeat = Some(None); }
            p.remind = reminders(&remind, no_remind);
            let missing = |what: &str, x: &str| Error::NotFound(format!("No {what} matches \"{x}\"."));
            if !common.check.is_empty() || !remove_check.is_empty() {
                let mut l = e.checklist.clone();
                for r in &remove_check { let n = l.len(); l.retain(|c| c.text != *r && c.id != *r); if l.len() == n { return Err(missing("checklist item", r)); } }
                p.checklist = Some(l.into_iter().map(CheckInput::Item).chain(common.check.iter().cloned().map(CheckInput::Text)).collect());
            }
            if !common.copy.is_empty() || !remove_copy.is_empty() {
                let mut l = e.copy.clone();
                for r in &remove_copy { let n = l.len(); l.retain(|c| c.label != *r); if l.len() == n { return Err(missing("copyable text", r)); } }
                // The same label replaces its text.
                for c in snippets(&common.copy)? { match l.iter_mut().find(|o| o.label == c.label) { Some(o) => o.text = c.text, None => l.push(c) } }
                p.copy = Some(l);
            }
            if !common.link.is_empty() || !remove_link.is_empty() {
                let mut l = e.links.clone();
                for r in &remove_link { let n = l.len(); l.retain(|c| c.label != *r && c.url != *r); if l.len() == n { return Err(missing("link", r)); } }
                l.extend(links(&common.link));
                p.links = Some(l);
            }
            let mut j = job_patch(run, &job, args)?;
            let added = read_env(&job)?;
            if !added.is_empty() || !remove_env.is_empty() {
                let mut env: BTreeMap<_, _> = e.job.iter().flat_map(|j| j.env.keys().map(|k| (k.clone(), None))).collect();
                for r in &remove_env { if env.remove(r).is_none() { return Err(missing("environment variable", r)); } }
                env.extend(added);
                j.env = Some(env);
            }
            if serde_json::to_value(&j)?.as_object().is_some_and(|o| !o.is_empty()) { p.job = Some(Some(j)); }
            let mut keep: Vec<AttachInput> = vec![];
            let new_files = files(&common)?;
            if !new_files.is_empty() || !remove_file.is_empty() {
                let mut l = e.attachments.clone();
                for r in &remove_file { let n = l.len(); l.retain(|a| a.name != *r && a.id != *r); if l.len() == n { return Err(missing("attachment", r)); } }
                keep.extend(l.into_iter().filter(|a| a.exists).map(|a| AttachInput::Full { path: a.path, link: a.linked }));
                keep.extend(new_files);
                p.attach = Some(keep);
            }
            if serde_json::to_value(&p)?.as_object().is_some_and(|o| o.is_empty()) { return invalid("Nothing to change. Pass at least one option."); }
            let e = change(&mut s, common.dry_run, |s| s.update_event(&e.id, &p, scope.parse()?, Some(&key), now))?;
            saved(&out, &s, &e, "Updated", common.dry_run, now)?;
        }
        Cmd::List { from, to, calendar, status, kind, unscheduled } => {
            for x in &status {
                if serde_json::from_value::<Status>(json!(x)).is_err() { return invalid(format!("Unknown status \"{x}\".")); }
            }
            let cal = calendar.map(|c| s.find_calendar(&c)).transpose()?;
            let items = if unscheduled { s.unscheduled(now)? } else {
                let plain = from.is_none();
                let today = to_utc(to_local(now, tz).date().and_hms_opt(0, 0, 0).unwrap(), tz);
                let a = from.map(|f| parse_when(&f, tz, now).map(|t| to_utc(t, tz))).transpose()?.unwrap_or(today);
                let b = to.map(|t| parse_when(&t, tz, now).map(|t| to_utc(t, tz))).transpose()?.unwrap_or(a + Duration::days(7));
                if b <= a { return invalid("--to must be after --from."); }
                let mut v = if plain { s.overdue(now)?.into_iter().filter(|i| i.start.as_deref() < Some(&*stamp(a))).collect() } else { vec![] };
                let seen: Vec<_> = v.iter().map(|i: &Item| i.r#ref.clone()).collect();
                v.extend(s.items(a, b, now)?.into_iter().filter(|i| !seen.contains(&i.r#ref)));
                v
            };
            let items: Vec<_> = items.into_iter().filter(|i| cal.as_ref().is_none_or(|c| c.id == i.calendar_id)
                && (status.is_empty() || status.contains(&serde_json::to_value(i.status).unwrap().as_str().unwrap().to_string()))
                && kind.as_deref().is_none_or(|k| (k == "job") == (i.kind == Kind::Job))).collect();
            out.done(json!({"timezone": tzname, "items": items}), || print_items(&items, tz));
        }
        Cmd::Show { event } => {
            let (e, key) = s.resolve(&event, now)?;
            let i = s.item_at(&e, &key, now)?;
            let mut v = event_json(&s, &e, now)?;
            v["current"] = json!(i);
            v["runs"] = json!(s.runs(Some(&e.id), 5)?);
            out.done(v, || show(&e, &i, &s));
        }
        Cmd::Search { query } => {
            let items = s.search(&query.join(" "), now)?;
            out.done(json!({"items": items}), || print_items(&items, tz));
        }
        Cmd::Move { event, to, scope } => {
            let (e, key) = s.resolve(&event, now)?;
            let to = parse_when(&to, e.zone(), now)?;
            let e = s.move_to(&e.id, &key, to, scope.parse()?, now)?;
            let key = if e.repeat.is_none() || scope == "this" { key } else { fmt_local(to) };
            let i = s.item_at(&e, &key, now)?;
            let w = warnings(&s, &e, now);
            out.done(json!({"item": i, "event": e.clone().masked(), "warnings": w}), || format!("Moved {} to {}", e.title, i.local.clone().unwrap_or_default().replace('T', " ")));
        }
        Cmd::Done { event } => mark(&mut s, &out, &event, "done", "Done:", now)?,
        Cmd::Undo { event } => {
            // A bare id for a repeating event would skip past the finished occurrence.
            let (e, mut key) = s.resolve(&event, now)?;
            if !event.contains('@') {
                if let Some(o) = s.occs(&e.id)?.into_iter().filter(|o| matches!(o.status.as_str(), "done" | "skipped")).max_by(|a, b| a.key.cmp(&b.key)) { key = o.key; }
            }
            s.set_status(&e.id, &key, "open", now)?;
            report(&s, &out, &e.id, &key, "Reopened", now)?;
        }
        Cmd::Skip { event } => mark(&mut s, &out, &event, "skipped", "Skipped", now)?,
        Cmd::Snooze { event, until } => {
            let (e, key) = s.resolve(&event, now)?;
            let t = match parse_duration(&until) { Ok(d) => now + Duration::seconds(d), Err(_) => to_utc(parse_when(&until, tz, now)?, tz) };
            if t <= now { return invalid("Snooze to a time in the future."); }
            s.snooze(&e.id, &key, t)?;
            report(&s, &out, &e.id, &key, "Snoozed", now)?;
        }
        Cmd::Check { event, item, off } => {
            let (e, key) = s.resolve(&event, now)?;
            s.set_check(&e.id, &key, &item, !off)?;
            report(&s, &out, &e.id, &key, if off { "Unticked in" } else { "Ticked in" }, now)?;
        }
        Cmd::Pause { event } => toggle(&mut s, &out, &event, false, now)?,
        Cmd::Resume { event } => toggle(&mut s, &out, &event, true, now)?,
        Cmd::Rm { event, scope } => {
            let (e, key) = s.resolve(&event, now)?;
            let scope: Scope = match (&e.repeat, scope) {
                (Some(_), None) => return invalid("This event repeats. Add --scope this, following or all."),
                (_, Some(x)) => x.parse()?,
                _ => Scope::All,
            };
            s.delete_event(&e.id, scope, Some(&key), now)?;
            out.done(json!({"deleted": e.id, "title": e.title, "occurrence": key}), || format!("Deleted {}", e.title));
        }
        Cmd::Run { event } => return run_job(&mut s, &out, &event, now),
        Cmd::Runs { event, limit } => {
            let id = event.map(|e| s.event(&e)).transpose()?.map(|e| e.id);
            let r = s.runs(id.as_deref(), limit)?;
            out.done(json!({"runs": r}), || if r.is_empty() { "No runs yet.".into() } else { r.iter().map(run_line).collect() });
        }
        Cmd::Logs { run, follow } => {
            let r = match s.run(&run) {
                Ok(r) => r,
                Err(_) => { let e = s.event(&run)?; s.runs(Some(&e.id), 1)?.pop().ok_or_else(|| Error::NotFound(format!("\"{}\" hasn't run yet.", e.title)))? }
            };
            if out.json && !follow {
                let text = std::fs::read(&r.log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                out.done(json!({"run": r, "output": text}), String::new);
            } else {
                let mut pos = 0;
                loop {
                    let live = follow && s.run(&r.id).is_ok_and(|r| r.status == "running");
                    pos = tail(&r.log, pos);
                    if !live { break; }
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            }
        }
        Cmd::Stop { run } => {
            let r = s.stop_run(&run)?;
            out.done(json!({"stopping": r.id}), || format!("Stopping {}", r.title));
        }
        Cmd::Calendar(c) => match c {
            CalCmd::List => {
                let v = s.calendars()?;
                out.done(json!({"calendars": v}), || v.iter().map(|c| format!("{}  {}  {}\n", c.id, c.color, c.name)).collect());
            }
            CalCmd::Add { name, color } => {
                let c = s.add_calendar(&name, color.as_deref())?;
                out.done(json!({"calendar": c}), || format!("Added {}  {}", c.name, c.color));
            }
            CalCmd::Edit { calendar, name, color } => {
                let c = s.update_calendar(&calendar, name.as_deref(), color.as_deref(), None)?;
                out.done(json!({"calendar": c}), || format!("Updated {}  {}", c.name, c.color));
            }
            CalCmd::Rm { calendar, force } => {
                let c = s.delete_calendar(&calendar, force).map_err(|e| match e {
                    Error::Conflict(m) => Error::Conflict(format!("{m} Add --force to do that.")),
                    e => e,
                })?;
                out.done(json!({"deleted": c.id, "name": c.name}), || format!("Deleted {}", c.name));
            }
        },
        Cmd::Apply { file, dry_run } => {
            let (text, base) = if file == "-" { (text_arg("@-")?, std::env::current_dir()?) } else {
                let p = std::path::absolute(store::expand_home(&file))?;
                (std::fs::read_to_string(&p).map_err(|_| Error::NotFound(format!("File not found: {file}")))?, p.parent().unwrap().to_path_buf())
            };
            let done = apply::apply(&mut s, serde_json::from_str(&text)?, &base, dry_run, now)?;
            let w = if scheduler_running(&s.home) { vec![] } else { vec!["Nothing is running the schedule. Open the Tidy app or start `tidy daemon`."] };
            out.done(json!({"dry_run": dry_run, "events": done, "warnings": w}), || {
                let mut o = if dry_run { "Dry run, nothing saved.\n".to_string() } else { String::new() };
                for d in &done { o += &format!("{:<9}  {}  {}\n", d.action, d.key, d.title); }
                o
            });
        }
        Cmd::Backup { file, include_secrets } => {
            let dest = std::path::absolute(&file)?;
            let m = backup::create(&s, &dest, include_secrets)?;
            out.done(json!({"file": dest, "manifest": m}), || format!("Backed up {} events to {}{}", m.events, dest.display(), if include_secrets { "" } else { "\nEnvironment variable values were left out. Use --include-secrets to keep them." }));
        }
        Cmd::Restore { file, yes } => {
            if !yes { return invalid("Restoring replaces everything in Tidy. Add --yes to go ahead."); }
            let (m, safety) = backup::restore(&mut s, &file)?;
            out.done(json!({"manifest": m, "previous_data": safety}), || format!("Restored {} events. Your previous data is in {}", m.events, safety.display()));
        }
        Cmd::Import { file } => {
            let f = file.or_else(legacy::find).ok_or_else(|| Error::NotFound("No data from the old Tidy app was found on this computer.".into()))?;
            let r = legacy::import(&mut s, &f, now)?;
            out.done(json!({"imported": r, "from": f}), || format!("Imported {} tasks and {} calendars. {} were already here.", r.tasks, r.calendars, r.already_there));
        }
        Cmd::Config { name, value } => {
            if let Some(v) = &value { s.set_setting(&name, parse_tz(v)?.name())?; }
            let v = s.tz();
            out.done(json!({(name.clone()): v}), || v.clone());
        }
        Cmd::Status => {
            let on = scheduler_running(&home);
            let next: Vec<_> = s.items(now, now + Duration::days(30), now)?.into_iter().filter(|i| i.start.as_deref() >= Some(&*stamp(now))).take(5).collect();
            let late = s.overdue(now)?.len();
            out.done(json!({"scheduler_running": on, "timezone": tzname, "home": home, "overdue": late, "next": next}), || {
                format!("Scheduler: {}\nTimezone: {tzname}\nData: {}\nOverdue: {late}\n\n{}", if on { "running" } else { "not running. Open the Tidy app or start `tidy daemon`" }, home.display(), print_items(&next, tz))
            });
        }
        Cmd::Daemon => {
            if scheduler_running(&home) { eprintln!("Another Tidy process is running the schedule. This one will take over if it stops."); }
            let flag = flag_on_signal()?;
            let mut host = Host::start(&home, |sig| match sig {
                Signal::Notice { notice, primary: true } if notice.kind != "done" => {
                    println!("{}  {}: {}", notice.created_at, notice.title, notice.body);
                    let _ = notify_rust::Notification::new().appname("Tidy").summary(&notice.title).body(&notice.body).show();
                }
                Signal::Error(e) => eprintln!("error: {e}"),
                _ => {}
            })?;
            eprintln!("Tidy is running the schedule. Press Ctrl+C to stop.");
            while !flag.load(Ordering::SeqCst) { std::thread::sleep(std::time::Duration::from_millis(200)); }
            host.stop();
        }
    }
    Ok(0)
}

fn fill_new(p: &mut EventPatch, c: &Common) -> Result<()> {
    p.copy = Some(snippets(&c.copy)?);
    p.links = Some(links(&c.link));
    p.checklist = Some(c.check.iter().cloned().map(CheckInput::Text).collect());
    let mut f = files(c)?;
    if c.dry_run {
        // Check the files without copying them.
        f = f.into_iter().map(|a| match a { AttachInput::Path(path) => AttachInput::Full { path, link: true }, x => x }).collect();
    }
    p.attach = Some(f);
    Ok(())
}

fn report(s: &Store, out: &Out, id: &str, key: &str, verb: &str, now: DateTime<Utc>) -> Result<()> {
    let i = s.item_at(&s.event(id)?, key, now)?;
    out.done(json!({"item": i}), || format!("{verb} {}{}", i.title, i.local.as_ref().map(|l| format!(" ({})", l.replace('T', " "))).unwrap_or_default()));
    Ok(())
}

fn mark(s: &mut Store, out: &Out, event: &str, status: &str, verb: &str, now: DateTime<Utc>) -> Result<()> {
    let (e, key) = s.resolve(event, now)?;
    s.set_status(&e.id, &key, status, now)?;
    report(s, out, &e.id, &key, verb, now)
}

fn toggle(s: &mut Store, out: &Out, event: &str, on: bool, now: DateTime<Utc>) -> Result<()> {
    let e = s.event(event.split('@').next().unwrap()).or_else(|_| s.event(event))?;
    let e = s.update_event(&e.id, &EventPatch { enabled: Some(on), ..Default::default() }, Scope::All, None, now)?;
    saved(out, s, &e, if on { "Resumed" } else { "Paused" }, false, now)
}

fn flag_on_signal() -> Result<Arc<AtomicBool>> {
    let flag = Arc::new(AtomicBool::new(false));
    let f = flag.clone();
    ctrlc::set_handler(move || f.store(true, Ordering::SeqCst)).map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(flag)
}

/// Prints a log from `pos` and returns the new position.
fn tail(path: &str, pos: u64) -> u64 {
    let Ok(mut f) = std::fs::File::open(path) else { return pos };
    if f.seek(std::io::SeekFrom::Start(pos)).is_err() { return pos; }
    let mut o = std::io::stdout().lock();
    let n = std::io::copy(&mut f, &mut o).unwrap_or(0);
    let _ = o.flush();
    pos + n
}

fn run_job(s: &mut Store, out: &Out, event: &str, now: DateTime<Utc>) -> Result<i32> {
    // Only an explicit occurrence is marked as run; a bare id is an extra run.
    let (e, at) = match s.event(event) {
        Ok(e) => (e, None),
        Err(_) => { let (e, k) = s.resolve(event, now)?; let at = s.item_at(&e, &k, now)?.start; (e, at.map(|a| parse_stamp(&a)).transpose()?) }
    };
    let owner = Owner::new(&s.home)?;
    let flag = flag_on_signal()?;
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let live = !out.json;
    let printer = std::thread::spawn(move || {
        let mut current: Option<(String, u64)> = None;
        loop {
            let next = rx.recv_timeout(std::time::Duration::from_millis(100));
            if let (true, Some((p, pos))) = (live, current.as_mut()) { *pos = tail(p, *pos); }
            match next {
                Ok(p) => current = Some((p, 0)),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {}
            }
        }
    });
    let r = runner::execute(s, &owner, &e.id, at, None, &flag, &mut |r| { let _ = tx.send(r.log.clone()); });
    drop(tx);
    let _ = printer.join();
    let r = r?;
    let ok = r.status == "success";
    if out.json {
        let text = std::fs::read(&r.log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        out.done(json!({"run": r, "output": text}), String::new);
    } else if !ok {
        eprintln!("{}: {}", r.status, r.error.unwrap_or_default());
    }
    Ok(if ok { 0 } else { 5 })
}
