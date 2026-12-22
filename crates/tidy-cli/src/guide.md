# Using Tidy from the command line

Tidy is a local calendar with two kinds of event:
- Task: something a person does. It can carry notes, files, links, text to copy and a checklist.
- Job: a script Tidy runs at a set time.

Rules for scripts and agents
- Add --json to any command. Success prints {"ok":true,...}; failure prints {"ok":false,"error":{"code","message"}}.
- Exit codes: 0 ok, 1 error, 2 bad usage or input, 3 not found, 4 conflict, 5 the job itself failed.
- Refer to an event by id, a unique start of the id (3+ characters), or its --key.
- For one occurrence of a repeating event use the "ref" from JSON output, e.g. 3f2a91@2026-12-24T18:00:00.
  Without the @ part, commands act on the latest unfinished occurrence, or the next one.
- Times: "2026-12-24 18:00", "tomorrow 9am", "fri 18:00", "in 2h", or ISO 8601 with an offset.
  They are read in --tz, or the default timezone (tidy config timezone).
- @file reads text from a file and @- reads standard input, for --notes and --copy.
- Files are copied into Tidy, so originals can be moved. --attach-link keeps a pointer instead.
- Pass --key with a stable name so you can find the event again. Adding the same key twice is a conflict.
- Changing commands take --dry-run where it helps: add, job, edit, apply.
- Jobs and reminders need the Tidy app or `tidy daemon` running. Check with tidy status.

Schedule a post someone will publish by hand
  tidy calendar add Patterns --color "#8A6FD1"
  tidy add "Post reel: grid systems" --calendar Patterns --at "2026-12-24 18:00" --tz Asia/Kolkata \
    --attach reel.mp4 --attach cover.jpg --copy caption=@caption.txt --copy "hashtags=#design #grid" \
    --link "Instagram=https://www.instagram.com/" --check "Upload reel" --check "Paste caption" \
    --remind 1h --remind 0 --key patterns-2026-12-24 --json

Schedule a script
  tidy job "Threads autopost" --run ./post.py --at "2026-12-24 09:00" --repeat weekdays \
    --env-file .env --timeout 5m --retries 2 --retry-delay 1m -- --account patterns
  tidy run <id>                 run it now and stream its output
  tidy runs <id>                past runs
  tidy logs <run-id>            output of one run
  Scripts receive TIDY_EVENT_ID, TIDY_EVENT_TITLE, TIDY_RUN_ID, TIDY_SCHEDULED_FOR and
  TIDY_ATTACHMENTS (one path per line).
  A late job runs once if it is under an hour late. Change that with --if-missed skip|run|always and --grace.

Schedule many at once
  tidy apply plan.json --dry-run --json
  tidy apply plan.json --json
  Every event needs a "key"; applying the same file again updates instead of duplicating.
  Fields left out are left alone. Lists that are given replace the old list. Paths are relative to the file.
  {
    "calendars": [{"name": "Patterns", "color": "#8A6FD1"}],
    "events": [{
      "key": "patterns-2026-12-24", "title": "Post reel", "calendar": "Patterns",
      "at": "2026-12-24 18:00", "tz": "Asia/Kolkata", "duration": "30m", "repeat": null,
      "notes": "Markdown **works**", "remind": ["1h", 0],
      "attach": ["reel.mp4", {"path": "/big/raw.mov", "link": true}],
      "copy": [{"label": "caption", "text": "..."}],
      "links": [{"label": "Instagram", "url": "https://www.instagram.com/"}],
      "checklist": ["Upload reel", "Paste caption"]
    }, {
      "key": "threads-daily", "title": "Threads autopost", "at": "2026-12-25 09:00", "repeat": "weekdays",
      "job": {"run": "post.py", "args": ["--account", "patterns"], "env": {"TOKEN": "..."},
              "timeout": "5m", "retries": 2, "retry_delay": "1m", "if_missed": "run", "grace": "1h"}
    }]
  }

Look around and tidy up
  tidy list                     the next 7 days, plus anything overdue
  tidy list --from today --to "in 30d" --status failed,overdue --calendar Patterns
  tidy list --unscheduled
  tidy show <id>                everything about one event
  tidy done <ref>               also: undo, skip, snooze <ref> 15m, check <ref> "Upload reel"
  tidy move <ref> "fri 18:00"   repeating events: --scope this|following|all (default this)
  tidy edit <id> --title "..."  repeating events: --scope all|following (default all)
  tidy rm <ref>                 repeating events: --scope this|following|all is required
  tidy backup ~/tidy.tidybackup
