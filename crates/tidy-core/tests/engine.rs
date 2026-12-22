use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
use tidy_core::host::{plan, remind};
use tidy_core::runner::{self, Owner};
use tidy_core::time::*;
use tidy_core::*;

struct Env { dir: tempfile::TempDir, s: Store }
fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("home")).unwrap();
    s.set_setting("timezone", "UTC").unwrap();
    Env { dir, s }
}
impl Env {
    fn file(&self, name: &str, body: &str) -> String {
        let p = self.dir.path().join(name);
        std::fs::write(&p, body).unwrap();
        p.to_string_lossy().into()
    }
}
fn at(s: &str) -> DateTime<Utc> { parse_stamp(&format!("{s}Z")).unwrap() }
fn patch(v: serde_json::Value) -> EventPatch { serde_json::from_value(v).unwrap() }
fn starts(v: &[Item]) -> Vec<String> { v.iter().map(|i| i.start.clone().unwrap()[..16].to_string()).collect() }

#[test]
fn a_due_job_is_claimed_exactly_once() {
    let mut v = env();
    let sh = v.file("a.sh", "true");
    let e = v.s.create_event(&patch(json!({"title": "J", "at": "2026-01-01 10:00", "job": {"run": sh}})), at("2026-01-01T09:00:00")).unwrap();
    let mut other = Store::open(&v.s.home).unwrap();
    assert!(plan(&mut v.s, "a", at("2026-01-01T09:59:59")).unwrap().is_empty());
    let now = at("2026-01-01T10:00:00");
    let n = plan(&mut v.s, "a", now).unwrap().len() + plan(&mut other, "b", now).unwrap().len() + plan(&mut v.s, "a", now + Duration::seconds(5)).unwrap().len();
    assert_eq!(n, 1);
    assert_eq!(v.s.runs(Some(&e.id), 9).unwrap().len(), 1);
}

#[test]
fn racing_schedulers_never_double_launch() {
    let mut v = env();
    let sh = v.file("a.sh", "true");
    for i in 0..20 { v.s.create_event(&patch(json!({"title": format!("J{i}"), "at": "2026-01-01 10:00", "job": {"run": sh}})), at("2026-01-01T09:00:00")).unwrap(); }
    let home = v.s.home.clone();
    let hs: Vec<_> = (0..6).map(|i| { let h = home.clone(); std::thread::spawn(move || plan(&mut Store::open(&h).unwrap(), &format!("o{i}"), at("2026-01-01T10:00:00")).unwrap().len()) }).collect();
    assert_eq!(hs.into_iter().map(|h| h.join().unwrap()).sum::<usize>(), 20);
}

#[test]
fn missed_runs_follow_the_policy() {
    let mut v = env();
    let sh = v.file("a.sh", "true");
    let made = at("2026-01-01T00:00:00");
    let mut mk = |t: &str, policy: &str, grace: &str| v.s.create_event(&patch(json!({"title": t, "at": "2026-01-01 10:00", "repeat": "daily", "job": {"run": sh, "if_missed": policy, "grace": grace}})), made).unwrap().id;
    let (soon, late, skip, always) = (mk("soon", "run", "3h"), mk("late", "run", "1h"), mk("skip", "skip", "3h"), mk("always", "always", "0"));
    // Off for three days, back two hours after the latest run.
    let l = plan(&mut v.s, "o", at("2026-01-04T12:00:00")).unwrap();
    let mut ids: Vec<_> = l.iter().map(|x| x.event_id.clone()).collect();
    ids.sort();
    let mut want = vec![soon.clone(), always];
    want.sort();
    assert_eq!(ids, want);
    assert!(l.iter().all(|x| x.at == at("2026-01-04T10:00:00")), "only the latest is caught up");
    for id in [&late, &skip] {
        let r = v.s.runs(Some(id), 9).unwrap();
        assert_eq!((r.len(), r[0].status.as_str()), (1, "missed"));
        assert!(r[0].error.as_ref().unwrap().contains("4 scheduled runs"));
    }
    assert!(plan(&mut v.s, "o", at("2026-01-04T12:00:01")).unwrap().is_empty());
    // The next day is back to normal.
    v.s.conn.execute("UPDATE runs SET status = 'success'", []).unwrap();
    assert_eq!(plan(&mut v.s, "o", at("2026-01-05T10:00:01")).unwrap().len(), 4);
}

#[test]
fn past_paused_moved_and_skipped_jobs() {
    let mut v = env();
    let sh = v.file("a.sh", "true");
    let now = at("2026-01-01T12:00:00");
    let past = v.s.create_event(&patch(json!({"title": "past", "at": "2026-01-01 11:59", "job": {"run": sh}})), now).unwrap();
    assert!(plan(&mut v.s, "o", now + Duration::seconds(5)).unwrap().is_empty(), "never fires for a time already past");
    // Rescheduling a job that has run makes it run again.
    let mut go = |to: &str, clock: &str| {
        v.s.move_to(&past.id, "once", parse_local(to).unwrap(), Scope::This, at(clock) - Duration::minutes(1)).unwrap();
        let n = plan(&mut v.s, "o", at(clock)).unwrap().len();
        v.s.conn.execute("UPDATE runs SET status = 'success'", []).unwrap();
        n
    };
    assert_eq!(go("2026-01-01T13:00", "2026-01-01T13:00:00"), 1);
    assert_eq!(go("2026-01-01T14:00", "2026-01-01T14:00:00"), 1);
    let d = v.s.create_event(&patch(json!({"title": "d", "at": "2026-01-02 09:00", "repeat": "daily", "job": {"run": sh}})), now).unwrap();
    v.s.set_status(&d.id, "2026-01-02T09:00:00", "skipped", now).unwrap();
    v.s.move_to(&d.id, "2026-01-03T09:00:00", parse_local("2026-01-03T15:00").unwrap(), Scope::This, now).unwrap();
    assert!(plan(&mut v.s, "o", at("2026-01-02T09:00:00")).unwrap().is_empty());
    assert!(plan(&mut v.s, "o", at("2026-01-03T09:00:00")).unwrap().is_empty());
    assert_eq!(plan(&mut v.s, "o", at("2026-01-03T15:00:00")).unwrap().len(), 1);
    v.s.conn.execute("UPDATE runs SET status = 'success'", []).unwrap();
    let on = |b: bool| patch(json!({"enabled": b}));
    v.s.update_event(&d.id, &on(false), Scope::All, None, at("2026-01-03T16:00:00")).unwrap();
    assert!(plan(&mut v.s, "o", at("2026-01-06T09:00:00")).unwrap().is_empty());
    v.s.update_event(&d.id, &on(true), Scope::All, None, at("2026-01-06T09:10:00")).unwrap();
    assert!(plan(&mut v.s, "o", at("2026-01-06T09:10:01")).unwrap().is_empty(), "resuming doesn't catch up");
    assert_eq!(plan(&mut v.s, "o", at("2026-01-07T09:00:00")).unwrap().len(), 1);
    assert!(plan(&mut v.s, "o", at("2026-01-08T09:00:00")).unwrap().is_empty(), "no overlap with a run still going");
}

fn go(v: &mut Env, job: serde_json::Value) -> Run {
    let e = v.s.create_event(&patch(json!({"title": "J", "job": job})), Utc::now()).unwrap();
    let o = Owner::new(&v.s.home).unwrap();
    runner::execute(&mut v.s, &o, &e.id, None, None, &Arc::new(AtomicBool::new(false)), &mut |_| {}).unwrap()
}

#[cfg(unix)]
#[test]
fn scripts_get_their_arguments_and_environment() {
    let mut v = env();
    std::fs::create_dir(v.dir.path().join("w")).unwrap();
    let sh = v.file("a b.sh", "echo \"$1|$TOKEN|$(basename \"$PWD\")|$TIDY_EVENT_TITLE\"; echo oops >&2");
    let cwd = v.dir.path().join("w");
    let r = go(&mut v, json!({"run": sh, "args": ["hi; rm $x"], "env": {"TOKEN": "s3"}, "cwd": cwd}));
    assert_eq!(r.status, "success");
    assert_eq!(std::fs::read_to_string(&r.log).unwrap(), "hi; rm $x|s3|w|J\noops\n");
    let py = v.file("p.py", "import sys; print('py'); sys.exit(3)");
    let r = go(&mut v, json!({"run": py}));
    assert_eq!((r.status.as_str(), r.exit_code), ("failed", Some(3)));
    let js = v.file("n.mjs", "console.log('node')");
    assert_eq!(go(&mut v, json!({"run": js})).status, "success");
    let r = go(&mut v, json!({"run": "definitely-not-a-program"}));
    assert!(r.error.unwrap().contains("Couldn't find"));
}

#[cfg(unix)]
#[test]
fn retries_until_success() {
    let mut v = env();
    let sh = v.file("r.sh", "echo x >> count; [ $(wc -l < count) -ge 3 ]");
    let r = go(&mut v, json!({"run": sh, "retries": 5, "retry_delay": 0}));
    assert_eq!((r.status.as_str(), r.attempt), ("success", 3));
    let n = v.s.notices_after(0, 9).unwrap();
    assert_eq!((n.len(), n[0].kind.as_str(), n[0].body.as_str()), (1, "job_ok", "Finished. Tried 3 times."));
}

#[cfg(unix)]
#[test]
fn a_timeout_kills_the_whole_process_group() {
    let mut v = env();
    let sh = v.file("t.sh", "sleep 60 & echo $! > pid; wait");
    let start = std::time::Instant::now();
    let r = go(&mut v, json!({"run": sh, "timeout": "1s"}));
    assert_eq!(r.status, "timeout");
    assert!(start.elapsed().as_secs() < 8);
    let pid: i32 = std::fs::read_to_string(v.dir.path().join("pid")).unwrap().trim().parse().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_ne!(unsafe { libc::kill(pid, 0) }, 0, "the child process should be gone");
}

#[cfg(unix)]
#[test]
fn stopping_and_quitting() {
    let mut v = env();
    let sh = v.file("s.sh", "sleep 60");
    let e = v.s.create_event(&patch(json!({"title": "J", "job": {"run": sh, "retries": 3}})), Utc::now()).unwrap();
    for quit in [false, true] {
        let (home, id, flag) = (v.s.home.clone(), e.id.clone(), Arc::new(AtomicBool::new(false)));
        let f2 = flag.clone();
        let t = std::thread::spawn(move || {
            let (mut s, o) = (Store::open(&home).unwrap(), Owner::new(&home).unwrap());
            runner::execute(&mut s, &o, &id, None, None, &f2, &mut |_| {}).unwrap()
        });
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert_eq!(runner::recover(&mut v.s, Utc::now()).unwrap(), 0, "a live run is left alone");
        if quit { flag.store(true, Ordering::SeqCst) } else { v.s.stop_run(&v.s.runs(Some(&e.id), 1).unwrap()[0].id).unwrap(); }
        assert_eq!(t.join().unwrap().status, if quit { "interrupted" } else { "stopped" });
    }
}

#[test]
fn a_crash_marks_the_run_interrupted_and_never_reruns_it() {
    let mut v = env();
    let sh = v.file("a.sh", "true");
    v.s.create_event(&patch(json!({"title": "J", "at": "2026-01-01 10:00", "job": {"run": sh}})), at("2026-01-01T09:00:00")).unwrap();
    plan(&mut v.s, "dead-process", at("2026-01-01T10:00:00")).unwrap();
    let now = at("2026-01-01T10:01:00");
    assert_eq!(runner::recover(&mut v.s, now).unwrap(), 1);
    assert!(plan(&mut v.s, "o", now).unwrap().is_empty());
    assert_eq!(v.s.runs(None, 1).unwrap()[0].status, "interrupted");
}

#[test]
fn reminders_fire_once_and_respect_snooze() {
    let mut v = env();
    let t0 = at("2026-01-01T08:00:00");
    let e = v.s.create_event(&patch(json!({"title": "Post", "at": "2026-01-01 10:00", "repeat": "daily", "remind": ["1h", 0]})), t0).unwrap();
    remind(&mut v.s, t0).unwrap();
    let mut fire = |c: &str| remind(&mut v.s, at(c)).unwrap();
    assert_eq!([fire("2026-01-01T08:59:59"), fire("2026-01-01T09:00:00"), fire("2026-01-01T09:00:01"), fire("2026-01-01T10:00:00")], [0, 1, 0, 1]);
    v.s.snooze(&e.id, "2026-01-01T10:00:00", at("2026-01-01T10:15:00")).unwrap();
    assert_eq!(remind(&mut v.s, at("2026-01-01T10:15:00")).unwrap(), 1);
    v.s.set_status(&e.id, "2026-01-02T10:00:00", "done", t0).unwrap();
    assert_eq!(remind(&mut v.s, at("2026-01-02T10:00:00")).unwrap(), 0, "done early means no reminder");
    for i in 0..5 { v.s.create_event(&patch(json!({"title": format!("T{i}"), "at": "2026-01-02 12:00"})), t0).unwrap(); }
    assert_eq!(remind(&mut v.s, at("2026-01-02T20:00:00")).unwrap(), 1, "a backlog arrives as one summary");
}

#[test]
fn statuses() {
    let mut v = env();
    let t0 = at("2026-01-01T00:00:00");
    let e = v.s.create_event(&patch(json!({"title": "D", "at": "2026-01-01 10:00", "repeat": "daily"})), t0).unwrap();
    v.s.set_status(&e.id, "2026-01-01T10:00:00", "done", t0).unwrap();
    let now = at("2026-01-03T12:00:00");
    let st: Vec<_> = v.s.items(t0, at("2026-01-05T00:00:00"), now).unwrap().iter().map(|i| i.status).collect();
    assert_eq!(st, [Status::Done, Status::Missed, Status::Overdue, Status::Upcoming]);
    // A window that ends before now must agree.
    assert_eq!(v.s.items(t0, at("2026-01-03T00:00:00"), now).unwrap()[1].status, Status::Missed);
    assert_eq!(v.s.overdue(now).unwrap().len(), 1);
    let (_, key) = v.s.resolve(&e.id, now).unwrap();
    assert_eq!(key, "2026-01-03T10:00:00");
    assert!(v.s.set_status(&e.id, "2026-01-03T11:00:00", "done", now).is_err(), "not a real occurrence");
    assert_eq!(v.s.resolve(&format!("{}@2026-01-02T10:00", &e.id[..6]), now).unwrap().1, "2026-01-02T10:00:00");
}

#[test]
fn rescheduling_a_series() {
    let mut v = env();
    let t0 = at("2026-01-01T00:00:00"); // Thursday
    let sh = v.file("f.txt", "x");
    let e = v.s.create_event(&patch(json!({"title": "W", "at": "2026-01-05 10:00", "repeat": "FREQ=WEEKLY;BYDAY=MO,WE;COUNT=6", "attach": [sh], "checklist": ["a"]})), t0).unwrap();
    let all = |s: &Store| starts(&s.items(t0, at("2026-03-01T00:00:00"), t0).unwrap());
    assert_eq!(all(&v.s).len(), 6);
    let l = |s: &str| parse_local(s).unwrap();
    v.s.move_to(&e.id, "2026-01-07T10:00:00", l("2026-01-08T11:00"), Scope::This, t0).unwrap();
    assert_eq!(all(&v.s)[..3], ["2026-01-05T10:00", "2026-01-08T11:00", "2026-01-12T10:00"]);
    v.s.set_status(&e.id, "2026-01-05T10:00:00", "done", t0).unwrap();
    v.s.set_status(&e.id, "2026-01-19T10:00:00", "skipped", t0).unwrap();
    // From the third on, a day later and at noon.
    let n = v.s.move_to(&e.id, "2026-01-12T10:00:00", l("2026-01-13T12:00"), Scope::Following, t0).unwrap();
    assert_ne!(n.id, e.id);
    assert_eq!(all(&v.s), ["2026-01-05T10:00", "2026-01-08T11:00", "2026-01-13T12:00", "2026-01-15T12:00", "2026-01-20T12:00", "2026-01-22T12:00"]);
    let items = v.s.items(t0, at("2026-03-01T00:00:00"), t0).unwrap();
    assert_eq!((items[0].status, items[4].status), (Status::Done, Status::Skipped), "state follows its occurrence");
    // Both halves share the file; deleting one keeps the other's.
    assert_eq!(n.attachments[0].path, v.s.event(&e.id).unwrap().attachments[0].path);
    v.s.delete_event(&e.id, Scope::All, None, t0).unwrap();
    assert!(v.s.event(&n.id).unwrap().attachments[0].exists);
    v.s.delete_event(&n.id, Scope::This, Some("2026-01-15T12:00:00"), t0).unwrap();
    v.s.delete_event(&n.id, Scope::Following, Some("2026-01-22T12:00:00"), t0).unwrap();
    assert_eq!(all(&v.s), ["2026-01-13T12:00", "2026-01-20T12:00"]);
}

#[test]
fn hourly_jobs_keep_going_through_dst_and_daily_ones_keep_their_time() {
    let mut v = env();
    let t0 = at("2026-03-01T00:00:00");
    let h = v.s.create_event(&patch(json!({"title": "H", "tz": "America/New_York", "at": "2026-03-07 00:00", "repeat": "hourly", "duration": 0})), t0).unwrap();
    let day = v.s.items(at("2026-03-08T05:00:00"), at("2026-03-09T04:00:00"), t0).unwrap();
    assert_eq!(day.len(), 23);
    let keys: std::collections::HashSet<_> = day.iter().map(|i| i.occurrence.clone()).collect();
    assert_eq!(keys.len(), 23);
    v.s.set_status(&h.id, &day[3].occurrence, "done", t0).unwrap();
    v.s.delete_event(&h.id, Scope::All, None, t0).unwrap();
    v.s.create_event(&patch(json!({"title": "D", "tz": "America/New_York", "at": "2026-03-07 09:00", "repeat": "daily"})), t0).unwrap();
    assert_eq!(starts(&v.s.items(at("2026-03-07T00:00:00"), at("2026-03-10T00:00:00"), t0).unwrap()), ["2026-03-07T14:00", "2026-03-08T13:00", "2026-03-09T13:00"]);
}

#[test]
fn applying_twice_changes_nothing() {
    let mut v = env();
    let reel = v.file("reel.mp4", "video");
    let doc = json!({"calendars": [{"name": "Patterns", "color": "#112233"}], "events": [
        {"key": "ig-1", "title": "Reel", "calendar": "Patterns", "at": "2026-12-24 18:00", "attach": ["reel.mp4"], "copy": [{"label": "caption", "text": "hello"}], "checklist": ["Upload", "Post"]}]});
    let base = v.dir.path().to_path_buf();
    let mut run = |doc: &serde_json::Value, dry| apply::apply(&mut v.s, serde_json::from_value(doc.clone()).unwrap(), &base, dry, at("2026-12-01T00:00:00")).unwrap()[0].action;
    assert_eq!(run(&doc, true), "created");
    assert_eq!(run(&doc, false), "created");
    let id = v.s.event("ig-1").unwrap().id;
    v.s.set_check(&id, "once", "1", true).unwrap();
    let mut run = |doc: &serde_json::Value, dry| apply::apply(&mut v.s, serde_json::from_value(doc.clone()).unwrap(), &base, dry, at("2026-12-02T00:00:00")).unwrap()[0].action;
    assert_eq!(run(&doc, false), "unchanged");
    let mut changed = doc.clone();
    changed["events"][0]["title"] = json!("Reel v2");
    assert_eq!(run(&changed, true), "updated");
    assert_eq!(run(&changed, false), "updated");
    let e = v.s.event("ig-1").unwrap();
    assert_eq!((e.id.clone(), v.s.all_events().unwrap().len(), e.title.as_str()), (id.clone(), 1, "Reel v2"));
    assert_eq!(v.s.occ(&id, "once").unwrap().checked, vec![e.checklist[0].id.clone()], "ticks survive");
    std::fs::remove_file(reel).unwrap();
    assert!(e.attachments[0].exists, "the stored copy doesn't depend on the original");
    // One bad event rolls back the whole file.
    let bad = json!({"calendars": [{"name": "New"}], "events": [{"key": "ok", "title": "x"}, {"key": "bad", "title": "y", "at": "nonsense"}]});
    assert!(apply::apply(&mut v.s, serde_json::from_value(bad).unwrap(), &base, false, Utc::now()).is_err());
    assert!(v.s.event("ok").is_err() && v.s.find_calendar("New").is_err());
    assert!(serde_json::from_value::<apply::Plan>(json!({"events": [{"titel": "typo"}]})).is_err());
}

#[test]
fn backup_and_restore() {
    let mut v = env();
    let (sh, reel) = (v.file("a.sh", "true"), v.file("reel.mp4", "video"));
    let now = Utc::now();
    let j = v.s.create_event(&patch(json!({"title": "J", "at": "2026-01-01 10:00", "repeat": "daily", "job": {"run": sh, "env": {"TOKEN": "hunter2secret"}}})), now).unwrap();
    v.s.create_event(&patch(json!({"title": "M", "attach": [reel]})), now).unwrap();
    let dest = v.dir.path().join("b.tidybackup");
    backup::create(&v.s, &dest, false).unwrap();
    // A second machine: attachments arrive, secrets don't, and nothing runs to catch up.
    let mut two = Store::open(&v.dir.path().join("two")).unwrap();
    backup::restore(&mut two, &dest).unwrap();
    let all = two.all_events().unwrap();
    assert_eq!(all.len(), 2);
    let file = all.iter().find(|e| e.title == "M").unwrap().attachments[0].path.clone();
    assert_eq!(std::fs::read_to_string(file).unwrap(), "video");
    assert_eq!(two.event(&j.id).unwrap().job.unwrap().env["TOKEN"], None);
    assert!(plan(&mut two, "o", Utc::now()).unwrap().is_empty());
    let o = Owner::new(&two.home).unwrap();
    let r = runner::execute(&mut two, &o, &j.id, None, None, &Arc::new(AtomicBool::new(false)), &mut |_| {}).unwrap();
    assert!(r.error.unwrap().contains("TOKEN"));
    let mut z = zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap();
    let mut db = vec![];
    std::io::copy(&mut z.by_name("tidy.db").unwrap(), &mut db).unwrap();
    assert!(!db.windows(13).any(|w| w == b"hunter2secret"), "no trace of the secret");
    // Same machine: undoes a delete, keeps the secret, and saved a safety copy first.
    let m = v.s.search("M", now).unwrap()[0].event_id.clone();
    v.s.delete_event(&m, Scope::All, None, now).unwrap();
    let (_, safety) = backup::restore(&mut v.s, &dest).unwrap();
    assert!(safety.is_file());
    assert_eq!(v.s.all_events().unwrap().len(), 2);
    assert_eq!(v.s.event(&j.id).unwrap().job.unwrap().env["TOKEN"].as_deref(), Some("hunter2secret"));
    assert!(backup::restore(&mut v.s, std::path::Path::new(&sh)).is_err());
    assert_eq!(v.s.all_events().unwrap().len(), 2);
}

#[test]
fn secrets_and_input_checks() {
    let mut v = env();
    let sh = v.file("a.sh", "true");
    let now = Utc::now();
    let e = v.s.create_event(&patch(json!({"title": "J", "job": {"run": sh, "env": {"A": "1", "B": "2"}}})), now).unwrap();
    let out = serde_json::to_value(e.clone().masked()).unwrap();
    assert!(out["job"]["env"]["A"].is_null());
    let e = v.s.update_event(&e.id, &patch(json!({"job": {"env": {"A": null, "C": "3"}}})), Scope::All, None, now).unwrap();
    let env = e.job.unwrap().env;
    assert_eq!((env["A"].as_deref(), env.get("B"), env["C"].as_deref()), (Some("1"), None, Some("3")));
    for bad in [json!({"title": " "}), json!({"title": "x", "links": [{"url": "javascript:alert(1)"}]}), json!({"title": "x", "links": [{"url": "file:///etc/passwd"}]}),
        json!({"title": "x", "calendar": "nope"}), json!({"title": "x", "repeat": "daily"}), json!({"title": "x", "attach": ["/nope"]}), json!({"title": "x", "job": {"run": "./nope.sh"}}),
        json!({"title": "x", "tz": "Mars/Base"}), json!({"title": "x", "job": {}})] {
        assert!(v.s.create_event(&patch(bad.clone()), now).is_err(), "{bad} should be rejected");
    }
}

#[test]
fn imports_the_old_app() {
    let mut v = env();
    let t = |id: &str, parent: Option<&str>, title: &str, done: bool, n: i64| json!({"id": id, "listId": "l", "parentId": parent, "title": title, "completed": done, "sortOrder": n, "createdAt": "", "updatedAt": ""});
    let f = v.file("todos.json", &json!({"lists": [{"id": "l", "name": "Work", "iconKey": "x", "colorValue": 4282090230u32, "sortOrder": 0}],
        "tasks": [t("1", None, "First", false, 0), t("2", None, "Second", true, 1), t("3", Some("1"), "Sub", true, 0), t("4", Some("3"), "Deep", false, 0)]}).to_string());
    let now = Utc::now();
    let r = legacy::import(&mut v.s, f.as_ref(), now).unwrap();
    assert_eq!((r.calendars, r.tasks), (1, 2));
    assert_eq!(v.s.find_calendar("work").unwrap().color, "#3B82F6");
    let u = v.s.unscheduled(now).unwrap();
    assert_eq!((u[0].title.as_str(), u[0].checklist_total, u[0].checked.len(), u[1].status), ("First", 2, 1, Status::Done));
    assert_eq!(legacy::import(&mut v.s, f.as_ref(), now).unwrap().already_there, 2);
}

#[cfg(unix)]
#[test]
fn two_hosts_share_one_schedule() {
    use std::sync::Mutex;
    let mut v = env();
    let sh = v.file("a.sh", "echo ran >> out");
    let seen = Arc::new(Mutex::new(0));
    let mk = || { let s = seen.clone(); host::Host::start(&v.s.home, move |x| if let host::Signal::Notice { primary: true, .. } = x { *s.lock().unwrap() += 1 }).unwrap() };
    let (mut a, mut b) = (mk(), mk());
    std::thread::sleep(std::time::Duration::from_secs(1));
    v.s.create_event(&patch(json!({"title": "J", "at": stamp(Utc::now() + Duration::seconds(2)), "job": {"run": sh}})), Utc::now()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5500));
    assert_ne!(a.is_primary(), b.is_primary());
    assert_eq!(std::fs::read_to_string(v.dir.path().join("out")).unwrap(), "ran\n");
    assert_eq!(*seen.lock().unwrap(), 1, "one notification, from one process");
    let (first, second) = if a.is_primary() { (&mut a, &mut b) } else { (&mut b, &mut a) };
    first.stop();
    std::thread::sleep(std::time::Duration::from_secs(5));
    assert!(second.is_primary(), "the other process takes over");
    second.stop();
}

#[test]
fn finds_the_current_occurrence_of_distant_and_finished_series() {
    let mut v = env();
    let t0 = at("2026-01-01T00:00:00");
    let far = v.s.create_event(&patch(json!({"title": "F", "at": "2099-01-01 09:00", "repeat": "daily"})), t0).unwrap();
    assert_eq!(v.s.current_key(&far, t0).unwrap(), "2099-01-01T09:00:00");
    let old = v.s.create_event(&patch(json!({"title": "O", "at": "2020-01-01 09:00", "repeat": "FREQ=DAILY;COUNT=3"})), t0).unwrap();
    assert_eq!(v.s.current_key(&old, t0).unwrap(), "2020-01-03T09:00:00");
}
