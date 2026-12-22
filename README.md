# Tidy

A calendar that can run things. Put your own tasks and your scripts on the same timeline, on your own computer, with no account.

- **Tasks** are things you do. They carry notes, files, links, text to copy, a checklist and reminders.
- **Jobs** are scripts Tidy runs: Python, shell, PowerShell, JavaScript or any program, with arguments, variables, a timeout, retries and saved output.
- Both can repeat, live in coloured calendars, and be dragged to another time.
- Everything in the app can also be done from the command line, so scripts and AI agents can fill your calendar.

## Command line

Install it from **Settings > Command line**. That adds `tidy` and `tidyctl` to `~/.local/bin`. They are the same program. macOS ships an unrelated `/usr/bin/tidy`, so use `tidyctl` if `tidy` opens that one.

```bash
tidyctl add "Post reel: grid systems" --calendar Patterns --at "tomorrow 18:00" \
  --attach reel.mp4 --attach cover.jpg --copy caption=@caption.txt \
  --check "Upload reel" --check "Paste caption" --remind 1h --json

tidyctl job "Threads autopost" --run ./post.py --at "tomorrow 9am" --repeat weekdays --retries 2
```

`tidyctl guide` prints full instructions, written so you can hand them to an agent.

## How the schedule works

- Jobs and reminders need Tidy running. Closing the window leaves it in the menu bar or tray; quitting stops the schedule. Turn on **Start Tidy at login** to keep it going, or use `tidyctl daemon` without the app.
- If your computer was asleep, a missed job runs once when it is under an hour late. Each job can change that.
- A job cut off by a crash or shutdown is marked interrupted and is not run again automatically, because it may have partly finished.
- Jobs run with your user's full permissions. Only schedule scripts you trust.

## Your data

A SQLite database, attached files and run logs live in one folder:

| System | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/studio.launchdoor.tidy` |
| Linux | `~/.local/share/studio.launchdoor.tidy` |
| Windows | `%APPDATA%\studio.launchdoor.tidy` |

Set `TIDY_HOME` to use another folder. Job variables are stored unencrypted there. They are hidden in output and left out of backups unless you ask for them.

## Develop

Needs Rust, Node 22 and the [Tauri system libraries](https://v2.tauri.app/start/prerequisites/).

```bash
npm install
npx tauri dev                 # run the app
cargo test && npm test        # core, command line and interface tests
npx tauri build               # installers in target/release/bundle
```

| Folder | What's there |
| --- | --- |
| `crates/tidy-core` | Storage, repeats, scheduler, script runner |
| `crates/tidy-cli` | The command line |
| `src-tauri` | Windows, tray, notifications |
| `src` | The Vue interface |
| `website` | The marketing site |

## Licence

See [LICENSE](LICENSE).
