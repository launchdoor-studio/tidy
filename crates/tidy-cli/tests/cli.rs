use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn cli(dir: &Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_tidyctl")).args(args).current_dir(dir).env("TIDY_HOME", dir.join("home")).env("SECRET_FROM_ENV", "zzz").output().unwrap();
    (o.status.code().unwrap(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}
fn j(dir: &Path, args: &[&str]) -> (i32, Value) {
    let mut a = vec!["--json"];
    a.extend(args);
    let (c, s) = cli(dir, &a);
    (c, serde_json::from_str(&s).unwrap_or_else(|e| panic!("{e}: {s}")))
}

/// The request this CLI exists for: an agent queues an Instagram reel with everything attached.
#[test]
fn an_agent_schedules_a_reel() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    std::fs::write(d.join("reel.mp4"), "video").unwrap();
    std::fs::write(d.join("caption.txt"), "Grid systems, explained.\nLine two = fine\n").unwrap();
    j(d, &["config", "timezone", "UTC"]);
    assert_eq!(j(d, &["calendar", "add", "Patterns", "--color", "#8A6FD1"]).0, 0);
    let add = ["add", "Post reel", "--calendar", "patterns", "--at", "2099-12-24 18:00", "--tz", "Asia/Kolkata", "--attach", "reel.mp4",
        "--copy", "caption=@caption.txt", "--link", "Instagram=https://www.instagram.com/?a=b", "--link", "https://x.com/?q=1", "--check", "Upload reel", "--check", "Paste caption", "--remind", "1h", "--key", "p-1"];
    let mut dry = add.to_vec();
    dry.push("--dry-run");
    let (c, v) = j(d, &dry);
    assert_eq!((c, v["dry_run"].as_bool()), (0, Some(true)));
    assert_eq!(j(d, &["show", "p-1"]).0, 3, "a dry run saves nothing");
    let (c, v) = j(d, &add);
    assert_eq!(c, 0, "{v}");
    let e = &v["event"];
    assert_eq!(v["current"]["start"], "2099-12-24T12:30:00.000Z");
    assert_eq!(e["copy"][0]["text"], "Grid systems, explained.\nLine two = fine");
    assert_eq!((e["links"][0]["label"].as_str(), e["links"][1]["url"].as_str()), (Some("Instagram"), Some("https://x.com/?q=1")));
    assert_eq!(std::fs::read_to_string(e["attachments"][0]["path"].as_str().unwrap()).unwrap(), "video");
    assert!(v["warnings"][0].as_str().unwrap().contains("tidy daemon"));
    assert_eq!(j(d, &add).0, 4, "same key twice");
    let id = e["id"].as_str().unwrap();
    assert_eq!(j(d, &["check", id, "upload reel"]).1["item"]["checked"].as_array().unwrap().len(), 1);
    let (_, v) = j(d, &["edit", id, "--check", "Reply to comments", "--remove-check", "Paste caption", "--copy", "caption=New", "--copy", "tags=#a", "--remove-file", "reel.mp4"]);
    assert_eq!((v["event"]["checklist"].as_array().unwrap().len(), v["event"]["copy"][0]["text"].as_str(), v["event"]["attachments"].as_array().unwrap().len()), (2, Some("New"), 0));
    assert_eq!(v["current"]["checked"].as_array().unwrap().len(), 1, "ticks survive an edit");
    assert_eq!(j(d, &["move", id, "2099-12-25 09:00"]).1["item"]["local"], "2099-12-25T09:00:00");
    assert_eq!(j(d, &["done", id]).1["item"]["status"], "done");
    assert_eq!(j(d, &["undo", id]).1["item"]["status"], "upcoming");
    let (_, v) = j(d, &["list", "--from", "2099-12-01", "--to", "2099-12-31", "--calendar", "Patterns"]);
    assert_eq!(v["items"].as_array().unwrap().len(), 1);
    assert_eq!(j(d, &["search", "tags", "reel"]).1["items"][0]["event_id"], id);
    assert_eq!(j(d, &["rm", id]).0, 0);
}

#[cfg(unix)]
#[test]
fn jobs_from_the_command_line() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    std::fs::write(d.join("post.sh"), "echo \"$1 $A $SECRET_FROM_ENV $B\"; exit ${CODE:-0}").unwrap();
    std::fs::write(d.join(".env"), "# c\nexport A=\"from file\"\nB=two=2\n").unwrap();
    let (c, v) = j(d, &["job", "Post", "--run", "post.sh", "--at", "2099-01-01 09:00", "--repeat", "weekdays", "--count", "3", "--env-file", ".env", "--env", "SECRET_FROM_ENV", "--retries", "1", "--retry-delay", "0", "--key", "k", "--", "--account"]);
    assert_eq!(c, 0, "{v}");
    assert_eq!(v["event"]["repeat"], "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;COUNT=3");
    assert!(!v.to_string().contains("zzz") && !v.to_string().contains("from file"), "secrets stay hidden");
    let (c, v) = j(d, &["run", "k"]);
    assert_eq!((c, v["output"].as_str()), (0, Some("--account from file zzz two=2\n")));
    assert_eq!(cli(d, &["run", "k"]).1, "--account from file zzz two=2\n", "output streams in full");
    j(d, &["edit", "k", "--env", "CODE=4", "--remove-env", "B"]);
    let (c, v) = j(d, &["run", "k"]);
    assert_eq!((c, v["run"]["exit_code"].as_i64(), v["run"]["attempt"].as_i64()), (5, Some(4), Some(2)));
    assert_eq!(v["output"], "--account from file zzz \n");
    assert_eq!(j(d, &["runs", "k"]).1["runs"].as_array().unwrap().len(), 4);
    assert!(j(d, &["logs", "k"]).1["output"].as_str().unwrap().starts_with("--account"));
    assert_eq!(j(d, &["pause", "k"]).1["current"]["status"], "paused");
    assert_eq!(j(d, &["rm", "k"]).0, 2, "a series needs a scope");
    assert_eq!(j(d, &["rm", "k", "--scope", "all"]).0, 0);
}

#[test]
fn errors_are_machine_readable() {
    let t = tempfile::tempdir().unwrap();
    for (args, code, name) in [(&["show", "nope"][..], 3, "not_found"), (&["add"], 2, "usage"), (&["add", "x", "--at", "soonish"], 2, "invalid"), (&["add", "x", "--attach", "gone.mp4"], 3, "not_found"),
        (&["restore", "x"], 2, "invalid"), (&["add", "x", "--at", "2099-01-01", "--repeat", "daily", "--until", "2099-02-01", "--count", "2"], 2, "usage"), (&["list", "--status", "bogus"], 2, "invalid")] {
        let (c, v) = j(t.path(), args);
        assert_eq!((c, v["ok"].as_bool(), v["error"]["code"].as_str()), (code, Some(false), Some(name)), "{args:?}: {v}");
    }
    let (c, g) = cli(t.path(), &["guide"]);
    assert!(c == 0 && g.contains("tidy apply"));
    let (_, v) = j(t.path(), &["status"]);
    assert_eq!(v["scheduler_running"], false);
}
