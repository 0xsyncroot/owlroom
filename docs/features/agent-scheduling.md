# Agent scheduling

Owlroom can persist agent wakeups and recurring routines in its app database. Scheduled prompts are owned by a chat session and fire through the same send pipeline as a normal user message, so tray state, notifications, transcript persistence, and provider selection stay consistent.

In a [Claude session](claude-sessions.md) the prompt is typed into the running CLI. If Claude is showing a question or a permission prompt at that moment, the prompt is not sent, because it could be taken as the answer.

## Agent tools

> [!NOTE]
> These tools are for agents other than Claude, such as Codex and Antigravity. Claude sessions do not have them. For a Claude session, create the task in the [Scheduled view](#scheduled-view) or with the [CLI](#cli). Schedules that Claude makes with its own tools stay inside the running CLI: Owlroom does not show them, and they stop when it stops.

Agents can schedule wakeups, monitor background tasks, and report progress through the built-in Owlroom MCP server.

| Tool | Purpose |
|---|---|
| `ScheduleWakeup` | Schedule a one-shot wakeup with `delaySeconds` or `fireAt`, plus a prompt and optional reason. |
| `CronCreate` | Create a routine from a standard 5-field cron expression in local time. |
| `CronList` | List persisted wakeups and routines. |
| `CronDelete` | Delete a routine by id or name. |
| `Monitor` | Subscribe to future output lines from a background task (Bash `run_in_background`, a backgrounded Agent/subagent, or a Workflow) instead of polling. |
| `report_agent_progress` | Add a milestone, blocker, or result to an existing child run in the Tasks panel. |

Codex and Antigravity can use these tools when connected to the desktop’s built-in MCP bridge. Scheduling and progress reporting stay available regardless of the **Agent Attachments** plugin toggle or the experimental Owlroom MCP interaction tools.

Wakeups and routines survive app restarts. If a fire time passes while Owlroom is closed, the scheduler fires the overdue task when the app starts again.

## Reporting delegated work

A parent agent or a child with MCP access can call `report_agent_progress` with the child’s `run_id`, a `kind` of `milestone`, `blocked`, or `result`, and a short `summary`. For example, a test worker might report “All 94 regression tests passed.” The Tasks panel shows the latest report alongside the status observed by the provider. A result can arrive while the worker is still running.

The run ID comes from the delegation. Use the Codex child thread ID or Antigravity child session ID. When Antigravity exposes only a delegation on the main session, use its tool call ID. The tool accepts runs belonging to the current chat and provider.

## Background task completion

In a Claude session, the CLI handles its own background tasks. This section is about agents other than Claude.

When an agent starts work in the background — a Bash command with `run_in_background`, a backgrounded Agent/subagent, or a Workflow — Owlroom watches the task and automatically re-invokes the agent when it finishes, so the agent reports the result back to you without needing a manual nudge. This works for every background task type the agent can launch, not just Bash, and long-running tasks are waited on until they complete rather than being abandoned.

If the owning workspace is archived, deleted, or otherwise has no worktree when a task comes due, Owlroom pauses the task instead of retrying it forever. The Automation settings row and `routine list` payload include the disabled reason and last error so you can delete or recreate the routine deliberately.

## CLI

The CLI exposes routines for automation and scripts:

```sh
owlroom routine list
owlroom routine create <session-id> "0 9 * * 1-5" "Check open PRs" --name weekday-prs
owlroom routine create <session-id> "30 14 28 2 *" "Review the launch checklist" --once
owlroom routine create --new-session <workspace-id> "0 9 * * 1-5" "Check open PRs"
owlroom routine create --new-workspace <repo-id> "0 9 * * 1-5" "Triage new issues" --backend anthropic --model opus
owlroom routine run weekday-prs
owlroom routine pause weekday-prs
owlroom routine resume weekday-prs
owlroom routine delete weekday-prs
```

`routine create` accepts literal prompts, `@file` prompts, and `-` for stdin, matching `chat send`. Pass `--new-session` to create a fresh chat session in the target workspace on each fire, or `--new-workspace` to create a fresh workspace (with its default session) in the target repository's folder on each fire. `routine resume` also re-arms a task that was switched off automatically (archived workspace, dispatch error) and clears its failure count. A one-shot wakeup that already fired can't be resumed — use `routine run` to fire it again.

<a id="loops-and-schedules-view"></a>

## Scheduled view

You can drive the same scheduling backend from the GUI without the agent involved.

Click **Scheduled** at the top of the sidebar, under **Dashboard** and **Artifacts**, to open the view. The row stays highlighted while the view is open. Like the Dashboard, it keeps the sidebar and header (panel toggles) in place — click **Scheduled** again, **Dashboard**, or a workspace to leave it.

The view is a live monitor for everything scheduled across every workspace and backend (Claude and Codex), whether you created it, an agent did, or the CLI did. It updates on its own as tasks are created, fire, fail, or change — no refresh needed.

**Summary line.** Counts of runs **in progress right now**, armed loops, armed one-shots, and tasks that **need attention**, plus which task fires next and a live countdown. Click the attention count to filter down to just those. **New scheduled task** sits at the right end of the line.

**Filters.** Narrow by status (**All**, **Active**, **Paused**, **Needs attention**, each with its count), by workspace, or by searching names, prompts, and schedules. Filters apply to every view. **Clear finished** deletes one-shots that already fired.

Switch between three views with **Week**, **Day**, and **List**. The page opens on Week each time (on List when the window is under 760px wide); the view you pick isn't remembered.

### Week view

A calendar of seven days starting today, so the next week is always ahead of you. Use the arrows to move a week at a time and **Today** to come back. Under 1100px wide it shows three days.

- Each fire is a chip at its time of day. Upcoming fires are projected from the task's schedule, starting at its next fire, so the calendar always agrees with the countdown. Filled chips are loops; outlined chips are one-shots.
- Past fires come from the run history and show their result: a check for a run that started, a red cross for one that failed. Owlroom keeps the last 50 runs of each task, so older history of a busy loop may be missing.
- Paused tasks show as dashed chips where they would fire. Tasks switched off by an error aren't projected; they appear under **Needs attention**.
- A loop that fires more often than every two hours (every 15 minutes, hourly in working hours) is drawn as one band per day in the **Repeating** row above the grid, with its cadence and how many times it fires a day. A loop that's running right now shows the running glyph.
- A line marks the current time.

Click a chip or band to open its card: the prompt, when it fires (or fired), the schedule in words and cron, the workspace and session, backend and model, and the last run with a link to its session. The card has **Run now**, **Edit** (for tasks that have not run yet), **Pause** / **Resume**, and **Delete** (click twice to confirm). Arrow keys move between chips in time order; Escape closes the card.

Beside the calendar, **Up next** lists what needs attention (with **Run now**), then the coming fires by day. A repeating loop shows once, with its next fire and how many more times it fires that day. Paused tasks sit at the bottom with **Resume**. Under 1100px wide, Up next moves above the calendar and shows the next five fires.

### Day view

One lane per task across 24 hours, for the day you pick. This is where every fire of a 15-minute loop is readable: past runs are grey (red if they failed), upcoming fires are drawn in the neutral data colour. Click a lane to open the task's card.

### List view

The full list, for managing tasks. It is split into:

- **Loops** — recurring cron routines.
- **Schedules** — one-shot wakeups and run-once cron routines.

Each row shows:

- A **status**: *Running* (its session has a turn in progress), *Active*, *Failing ×N* (still armed, but recent fires errored), *Off* (switched off automatically, with the reason — e.g. the workspace was archived), *Paused*, or *Done* (a one-shot that already fired).
- The schedule in plain language next to the raw cron expression, a **countdown bar** to the next fire, and when it last ran.
- The **provider and model** the fired turn will run on, when the task pins one.
- The target **workspace › session** (or **repository › new workspace each run**). Click the session to jump to it. For *new session each run* and *new workspace each run* tasks, **open** next to "last run" jumps to the workspace and session the most recent fire created.
- The last error inline when a task is failing or off.

Expand a row to see the full prompt, the reason (for agent-created wakeups), and its **recent runs** — each with its outcome, whether it was triggered manually, and a link to the session it landed in.

Row actions: **Run now** (same as `routine run`), **Edit** (available until the task's first run), **Pause** / **Resume**, and **Delete** (click twice to confirm). Resuming re-arms the task at its next cron match (or its original fire time, firing immediately if that passed while paused) and clears the failure count.

At the bottom, **Recent activity** lists the latest fires across every task.

The **Scheduled** row in the sidebar says how things stand at its right edge, showing the first of these that applies: how many tasks need you ("1 needs you", in the needs-you colour), **Running** with the running glyph while a scheduled run is in progress, or the number of armed tasks. It shows nothing when no task is armed, and the status drops out before the label when the sidebar is too narrow for both. Hover the row for the full breakdown of looping, scheduled and attention counts. The same list (without the monitoring extras) also appears under **Settings → Automation**.

### Creating and editing a task from the GUI

The **New scheduled task** button at the top of the page opens a dialog. It asks for the prompt, when it runs, and where.

**Templates.** While nothing is scheduled, the page offers six tasks to start from: an overview of pull requests, issue triage, a dependency check, flaky tests, a draft of release notes, and a lead that works through the tasks in `TODO.md`. In the dialog they are under **Templates**, below the prompt. A template fills in the prompt, the time and the name, and each run starts a new session. Change what you like before you click **Schedule**. The first two and the one for flaky tests need the GitHub CLI `gh`, signed in.

**When.** Choose between:

- **One time**: pick the day in a calendar and type the time, or click **In 15 minutes**, **In 1 hour** or **Tomorrow at 9:00**. The line below says when it runs and how long that is from now.
- **Repeating**: every few minutes, every few hours, every day, Monday to Friday, or on the days you choose. **Custom (cron)** takes a standard 5-field cron expression such as `0 9 * * 1-5`. The line below shows the next three runs.

Times are those of this computer's clock. When its time zone changes, a repeating task keeps its hour of the day.

**Where.** Pick a **Project** and a **Session** of it. **Goes on in this session** sends each run there. **Starts a new session** opens a fresh one in the project's folder for each run, named after the task, or after its prompt when the task has no name. The dialog can target any project, not just the one you have open. **Add project…** at the end of the list adds a folder that Owlroom does not know yet, or makes a new one, and what you wrote stays.

**Choosing a model.** Leave the menu below the prompt on **Default model** to inherit your configured default provider and model at fire time, or pick any enabled provider's model (Claude, Codex, Antigravity, Ollama, etc.) to pin it on the task.

**Editing before first run.** Any scheduled task or loop that has not yet fired (neither on schedule nor via **Run now**) exposes an **Edit** button on its List row and calendar card, reopening the dialog prefilled with its current type, target, model, schedule, and prompt. Once a task has run, it can no longer be edited.

### Seeing what fired

When a task fires, the triggering prompt renders in the target chat as a normal user message, tagged with a **Scheduled** badge so it's clear the agent's work was kicked off by the scheduler and not typed by you. In a Claude session the prompt is sent like a message that was typed there.

Your prompt comes first in that message. A short note after it tells the agent that a schedule sent it. A prompt that starts with `/`, such as `/review`, goes out exactly as you wrote it, so the agent runs it as a command.

### When it runs, and when not

- **Owlroom has to be running.** Closing the window is fine: while a task is armed, Owlroom stays in the system tray. **Quit** in the tray menu ends it.
- **The computer was asleep, or Owlroom was closed.** The task runs once when it is back, within about a minute after the computer wakes up. A repeating task does not make up for each missed time.
- **Several tasks at the same time.** Up to three start side by side, and the next ones as soon as one of them has started. Tasks for the same session go in one after the other.
- **Claude is busy or asks something.** A one-time task is tried again for an hour. A repeating task skips that time and comes back at its next one.
- **A task can start a team.** Use **Starts a new session** and a prompt for a [lead session](lead-sessions.md). Every session it opens is a Claude of its own and takes memory of its own. Leave enough time between the runs, because a new run does not wait for the last one to finish.

### Slash commands

In the chat view, you can create tasks for the current session without opening the dialog:

```
/loop 5m run the test suite
/schedule 2026-06-01T09:00 cut the release branch
/schedule                              # opens the dialog (no args)
/schedule write the weekly status update  # opens the dialog, prompt prefilled
```

`/loop <interval> <prompt>` translates an interval into a cron expression and creates a recurring routine in the current session. The interval must evenly divide its unit: minutes that divide an hour (e.g. `1m`, `5m`, `15m`, `30m`), hours that divide a day (e.g. `1h`, `2h`, `6h`, `12h`), or `1d`. Any other interval (sub-minute, or one that doesn't divide evenly) opens the dialog in cron mode so you can write the expression directly.

`/schedule <when> <prompt>` accepts a leading timestamp — `YYYY-MM-DD`, `YYYY-MM-DDTHH:MM`, or a date and time as two tokens (`YYYY-MM-DD HH:MM`) — interpreted in your local time. If both the time and prompt are present, it creates the wakeup inline; otherwise it opens the dialog prefilled with whatever you provided.
