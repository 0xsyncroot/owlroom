# Diagnostics and logging

Owlroom writes structured, daily-rotated logs to disk so user-reported bugs can be reconstructed from the file alone — without needing the user to reproduce while the app is attached to a debugger. The pipeline is on by default in every build.

## Where logs live

The default log directory is `~/.owlroom/logs/` (sibling to `~/.owlroom/workspaces` and `~/.owlroom/plugins`). Files are named `owlroom.<YYYY-MM-DD>.log` (the `tracing-appender` layout is `<prefix>.<date>.<suffix>`) and rotate daily. A startup retention sweep deletes anything older than 14 days so the directory never grows unbounded.

You can override the location with the `OWLROOM_LOG_DIR` environment variable — handy when running multiple dev instances side-by-side and you want each one's logs in its own folder.

Every log line carries the process PID, so even when two Owlroom instances share the same daily file you can demux by `grep pid=NNN`.

## Diagnostics in the settings

The Diagnostics section in Settings (between **Editor** and **Git**) gives you three controls without ever needing to touch an environment variable.

### Log level

Restart-required filter applied to the file log when `RUST_LOG` is unset. Choose:

| Level | Captures |
|-------|----------|
| `default` | `info` overall plus `debug` for Owlroom's own crates, with `mdns_sd` capped at `warn` — the shipping default |
| `warn` | warnings and errors only |
| `info` | startup, shutdown, every Tauri command lifecycle event |
| `debug` | the above plus Owlroom debug events and span timings for slow ops (DB migrations, git fetches, diff parsing, agent spawns) |
| `trace` | maximum Owlroom detail; not recommended for normal use |

The in-app selector scopes coarse levels to Owlroom's own crates and keeps dependencies below debug/trace. It also caps `mdns_sd` at `warn` so mDNS packet chatter does not flood the daily log.

If `RUST_LOG` is set in the process's environment, this select is locked and a banner explains why — `RUST_LOG` always wins so the env var workflow is preserved.

### Frontend log verbosity

How much of the React side's `console.*` output is mirrored into the daily log. Takes effect immediately, no restart needed.

| Verbosity | Mirrored sources |
|-----------|------------------|
| **Errors only** *(default)* | uncaught browser errors, promise rejections, React error-boundary catches, `console.error` |
| **Errors + warnings** | the above plus `console.warn` |
| **Everything** | the above plus `console.log` and `console.info` |

Browser-side uncaught errors and unhandled promise rejections are always captured, regardless of verbosity — only the explicit `console.*` calls are gated. React's StrictMode warnings are forwarded under "Errors + warnings" if you need to see them in the file log.

### Open logs folder / copy path

Two buttons. The first reveals the log directory in your file manager (Finder on macOS, the system handler on Linux/Windows). The second copies the path to your clipboard — useful for pasting into a bug report.

## Filtering verbosity by domain

When investigating a specific subsystem, use a per-domain `RUST_LOG` filter rather than turning every domain up to `trace`. `RUST_LOG` is honored verbatim, so it can still enable dependency targets when you deliberately need them. Every event in Owlroom is emitted under an `owlroom::<domain>` target. The examples are for Linux. On Windows, set the variable in PowerShell and open the app from there: `$env:RUST_LOG='owlroom::chat=trace'; .\Owlroom.exe`.

```bash
# Only chat lifecycle events
RUST_LOG=owlroom::chat=trace owlroom-app

# Chat plus MCP supervision
RUST_LOG=owlroom::chat=trace,owlroom::mcp=debug owlroom-app

# Everything from the React webview
RUST_LOG=owlroom::frontend=trace owlroom-app
```

Established domains:

| Target | Covers |
|--------|--------|
| `owlroom::startup` | process boot, paths, multi-instance warning |
| `owlroom::panic` | Rust panic hook output (with backtrace) |
| `owlroom::db` | database open, migrations, and compaction |
| `owlroom::chat` | turn lifecycle, persistent session reuse / respawn |
| `owlroom::agent` | Claude CLI subprocess events |
| `owlroom::backend` | alternative-provider gateway |
| `owlroom::mcp` | MCP supervisor and server registration |
| `owlroom::plugin` | Lua plugin runtime + Claude-Code marketplace |
| `owlroom::git` | git CLI shellouts |
| `owlroom::diff` | diff parsing |
| `owlroom::scm` | PR / CI provider plugin invocations |
| `owlroom::pty` | terminal spawn / exit |
| `owlroom::voice` | Whisper / Speech.framework |
| `owlroom::ws` | WebSocket server (remote workspaces) |
| `owlroom::ipc` | local CLI ↔ GUI socket |
| `owlroom::remote` | remote-control commands |
| `owlroom::latency` | how long each part of a message takes, and sends that hold up others |
| `owlroom::ui` | theme load, settings persistence |
| `owlroom::frontend` | events forwarded from the React webview |
| `owlroom::updater` | update checks (off for now), boot probation, and rollback |

## Voice click→prompt latency

Every mic click logs a structured event on the `owlroom::voice` target so the time between clicking the mic and the recorder opening is visible in the daily log. The event fires whether the start succeeded or not:

- **Success** — info level, `provider_id`, `total_ms` (full command duration), and `stream_open_ms` (just the cpal input-stream open).
- **Failure** — error level, with the propagated error string (permission denied, model missing, recorder open failure, already-active recording, etc.) on the same target.

```
2026-05-08T17:32:14.123Z  INFO  owlroom::voice  voice_start_recording{provider_id=apple-speech total_ms=312 stream_open_ms=308}: voice start recording latency
```

To watch in real time, tail the daily log file (path under **Settings → Advanced → Diagnostics → Reveal in file manager**) or run with `RUST_LOG=owlroom::voice=info owlroom-app`. Useful when filing a bug report about voice startup feeling slow — copy the matching line into the report and the relevant timings are right there.

There is no cold/warm dimension on the event because Owlroom intentionally does not prewarm voice subsystems at launch (this keeps macOS from showing an unprompted microphone permission dialog on boot). Treat every click as a cold start.

## How long a message takes

Each message to Claude writes the time of its parts to the log, on the `owlroom::latency` target. Each machine measures only its own part, so the clocks of the two machines don't have to agree. The words of the message are not in the log.

| Line | Where | What it says |
|------|-------|--------------|
| `message to another machine` | the machine you write on | `sent_ms` until the message had left, `answered_ms` until the other machine said that Claude has it, `network_ms` for the network there and back |
| `message from another machine` | the machine that runs Claude | `lane_ms` until the messages before it were in line, `answered_ms` until the answer had left |
| `message to Claude` | the machine that runs Claude | `waited_ms` in the line in front of Claude, `typed_ms` to hand it to the program, `tries`, and in `held` why it had to wait. Also for messages from the same machine (`from_here=true`) |
| `Claude answers` | the machine that runs Claude | `first_words_ms` from the prompt to the first words of the answer, with the tools Claude used before them |
| `slow send` | the machine that runs Claude | something of `bytes` took half a second or longer to leave: `waited_ms` behind others, `sent_ms` for itself |
| `sent in parts` | the machine that sends a large file | a file of `bytes` took `sent_ms`, and let others go in between |

The first two lines of a message have the same `request` and `chat_session_id`. To see them all:

```bash
grep owlroom::latency ~/.owlroom/logs/owlroom.*.log
```

- **`network_ms` is high:** the network between the machines is slow.
- **`waited_ms` of `message to Claude` is high:** Claude was busy or asked something. In a session with a terminal, somebody may have typed there.
- **`first_words_ms` is high:** Claude itself took the time.
- **There are `slow send` lines:** much output held up everything else on that connection, or a large file did because the other machine has an older version of Owlroom.

## File format

Logs default to a compact text format (one event per line, with a tab-separated key=value tail of structured fields):

```
2026-05-08T17:32:14.123Z  INFO  owlroom::chat  send_chat_message{chat_session_id=4f… workspace_id=ws-abc…}: turn dispatched
```

For machine-parseable output set `OWLROOM_LOG_FORMAT=json` before launching — every event becomes a JSON line, which is friendlier to `jq` post-mortems:

```bash
OWLROOM_LOG_FORMAT=json owlroom-app
# Later:
jq 'select(.target=="owlroom::chat" and .level=="ERROR")' \
  ~/.owlroom/logs/owlroom.2026-05-08.log
```

## Database compaction on upgrade

Owlroom stores app state in `owlroom.db` under the OS data directory (`~/Library/Application Support/owlroom/` on macOS, `$XDG_DATA_HOME/owlroom/` on Linux, and `%APPDATA%/owlroom/` on Windows unless `OWLROOM_DATA_DIR` overrides it).

Older builds left SQLite auto-vacuum disabled, so deleting checkpoint snapshots could free pages inside SQLite without shrinking the database file on disk. The first launch of a build with database compaction may run a one-time SQLite `VACUUM` to apply incremental auto-vacuum and reclaim those stranded pages. For very large databases, startup can pause while that rewrite finishes. Other database connections wait up to 30 seconds for the maintenance lock before retrying on a later open.

After conversion, routine database opens only check that the compaction mode is in place. High-churn delete paths, such as checkpoint and workspace cleanup, run bounded incremental vacuum work after the delete commits. To inspect this lifecycle, filter logs for the `owlroom::db` target.

## Update boot-health rollback

> [!NOTE]
> In-app updates are off, so none of this runs today. The code is in place for later.

After an in-app update, Owlroom starts the new build on a short probation window (20 s by default). During that window Owlroom records boot-stage breadcrumbs in the probation sentinel: process start, webview creation, React mount, initial workspace-data loading, and any initial-data load error. The React app sends the final boot heartbeat after the first commit past the loader (`viewStateHydrated` is true and `loadInitialData` resolved). If that heartbeat never arrives, Owlroom treats the update as failed to start and tries to restore the previous self-contained install.

When rollback succeeds, the next launch shows a native dialog saying which version failed, which version was restored, and the last boot stage reached. Startup failures, initial workspace-load failures, and slow starts get different wording so the report starts from the right symptom. When rollback cannot be applied (for example, there was no usable previous-install backup or the install location could not be replaced), Owlroom writes a no-loop failure report and shows a dialog with the failed version, the captured boot stage, and a release URL.

A force-quit during the probation window leaves the sentinel on disk; the next launch increments the attempt counter and treats `attempts >= 2` as "this build runs" (the user already booted past the timer once), clears the sentinel, and skips arming the timer. This avoids spurious rollbacks on an otherwise healthy build whose user happens to quit during every probation window.

Backups under `~/.owlroom/updates/previous/` are pruned to a single generation each time `prepare_for_update` runs, so the directory does not grow unbounded across updates.

Useful files for a rollback bug report:

| File | Meaning |
|------|---------|
| `~/.owlroom/updates/previous/<version>/` | Backup of the previous self-contained install, when one was available. |
| OS data dir `boot-probation.json` | Internal sentinel for the update currently on probation. Cleared after a healthy boot. |
| OS data dir `boot-rollback-report.json` | One-shot report consumed on next launch to show the native rollback dialog. Includes the failed boot stage, probation timeout, rollback execution error (if any), and a bounded tail of the failed build's daily log. |
| `~/.owlroom/logs/owlroom.<DATE>.log` | Structured timeline under the `owlroom::updater` target. |

The OS data dir is `~/Library/Application Support/owlroom/` on macOS, `$XDG_DATA_HOME/owlroom/` on Linux, and `%APPDATA%/owlroom/` on Windows unless `OWLROOM_DATA_DIR` overrides it.

### Tuning the probation window

`OWLROOM_BOOT_PROBATION_SECS` overrides the default 20 s probation. Useful for slow first-launch scenarios (e.g. cold-cache Linux builds where libwebkit2gtk dynamic loading dominates startup time) and for shrinking the window while testing the rollback path locally. Values are clamped to the range 1–120 s; non-numeric values fall back to the default. Setting `OWLROOM_BOOT_PROBATION_SECS=2` plus an artificial pre-render hang in the React tree is the recommended way to exercise the rollback dialog from a dev build.

## Filing a bug report

1. Reproduce the issue.
2. **Settings → Advanced → Diagnostics → Copy path** to grab the log directory.
3. Open the most recent `owlroom.<DATE>.log` — that's your timeline.
4. If you want fuller detail, switch the **Log level** to `debug`, restart Owlroom, reproduce, and the file log will include span timings + every command's entry/exit fields.
5. Attach the relevant log file to the GitHub issue along with the reproduction steps.

The frontend-bridge default catches React render crashes and uncaught browser errors automatically, so the file log usually has enough context to triage even if you can't reproduce on demand.
