# Command-line client

The `owlroom` CLI talks to the running desktop app over a local socket. Most operations flow through the GUI's own command core — so tray icons, notifications, and the workspace list update live as the CLI works.

Most subcommands require the desktop app to be running. If it isn't, they exit with a clear "open the desktop app first" message rather than silently degrading. Two exceptions:

- `owlroom completion <shell>` is purely local — it generates a clap-driven completion script and writes it to stdout, no IPC at all.
- `owlroom version` always prints the CLI's own version, then attempts to query the GUI for its version on top — if the GUI isn't reachable it prints a "GUI not reachable" note instead of erroring out.
- `owlroom agent run` and `owlroom agent report` wrap a script's own commands, so they never fail because Owlroom is unavailable: `agent run` falls back to running the command plainly, and `agent report` does nothing. See [Tracking agent runs from scripts](#tracking-agent-runs-from-scripts).

## Installation

The `owlroom` binary ships inside the desktop app bundle. Use the in-app installer in **Settings > General > Command line**, which symlinks the bundled binary onto your `PATH`.

To install shell completion:

```sh
# zsh
owlroom completion zsh > ~/.zsh/completions/_owlroom

# bash
owlroom completion bash > ~/.bash_completions/owlroom

# fish
owlroom completion fish > ~/.config/fish/completions/owlroom.fish
```

## Quick reference

```sh
owlroom --help                       # Top-level usage
owlroom capabilities                 # JSON manifest of supported IPC methods
owlroom version                      # GUI app + protocol version
```

Output formats vary by subcommand:

- **Table by default, JSON with `--json`**: `workspace list`, `repo list`, `pr list`, `plugin list`, and `factory list`, `factory show`, `factory run list`, `factory events`, `factory owner-action list` — these have a human-readable table renderer; pass `--json` to get the raw JSON for scripting.
- **Text by default, JSON with `--json`**: `doc publish`, `doc search` and `doc meta` print plain lines; pass `--json` for the result object.
- **Always JSON**: every other IPC-backed command except `agent` (`capabilities`, `chat *`, `workspace create`, `workspace archive`, `pr show`, `plugin invoke`, `rpc`, etc.) returns JSON straight from the GUI, regardless of `--json`.
- **Plain text**: `version` prints two human-readable lines (CLI version + GUI version when reachable). `completion <shell>` writes the generated shell-completion script to stdout.
- **The wrapped command's output only**: `agent run` adds nothing to stdout or stderr, and `agent report` prints nothing on success.

## Workspaces

```sh
owlroom workspace list                          # Active workspaces
owlroom workspace list --json                   # Scriptable output
owlroom workspace create <repo-id> <name>       # New workspace on a fresh worktree
owlroom workspace archive <id>                  # Archive (worktree removed; chat preserved)
owlroom workspace archive <id> --delete-branch  # Force-delete the branch on archive
owlroom workspace allow-code <id>               # Let code from a fork run its scripts and env
owlroom workspace purge --repo <repo-id>        # Permanently delete archived workspaces in a repo
owlroom workspace purge --repo <repo-id> --older-than-days 90 --dry-run
```

`workspace purge` only ever removes **archived** workspaces — the server rejects Active IDs. Add `--older-than-days N` to restrict by age, and `--dry-run` to preview the IDs without deleting.

`workspace allow-code` allows the code of a [fork's workspace](untrusted-code.md#allow-the-code) once you confirm in the app.

`workspace create` returns the new workspace's ID **and** a `default_session_id` that you can immediately target with `chat send`.

## Chat sessions

```sh
# Inspect
owlroom chat list <workspace-id>
owlroom chat list <workspace-id> --include-archived
owlroom chat show <session-id>                  # Snapshot: metadata, recent messages, pending controls
owlroom chat show <session-id> --limit 50 --before <message-id>
owlroom chat turns <session-id>                 # Persisted completed turns + tool activity
owlroom chat attachments <session-id>           # Attachment metadata
owlroom chat attachment-data <attachment-id>    # Full body as base64

# Lifecycle
owlroom chat create <workspace-id>
owlroom chat rename <session-id> <new-name>
owlroom chat archive <session-id>
owlroom chat stop <session-id>                  # Stop a running agent turn
owlroom chat reset <session-id>                 # Reset Claude resume state
owlroom chat clear-attention <session-id>
```

## Sending and steering prompts

```sh
# Send a fresh prompt (kicks off an agent turn)
owlroom chat send <session-id> "Refactor the auth middleware"
owlroom chat send <session-id> @./prompts/task.md         # @file reads from disk
owlroom chat send <session-id> -                          # `-` reads from stdin

# Mid-turn steering: queue a follow-up while the agent is running
owlroom chat steer <session-id> "Also update the tests"
```

`chat send` mirrors every lever the GUI's chat input bar exposes:

```sh
owlroom chat send <session-id> @./prompt.md \
  --model opus \
  --plan \
  --thinking \
  --effort high \
  --chrome \
  --permission standard

# Pick the agent backend (and its model) for this turn
owlroom chat send <session-id> "Port this to Rust" --backend codex --model gpt-6-sol
```

Boolean flags are tri-state — pass `--plan` to force on, `--no-plan` to force off, or omit both to inherit the GUI default. This lets a script override a workspace-level toggle in either direction without rewriting settings.

| Flag | Values | Effect |
|---|---|---|
| `--model` | `opus`, `sonnet`, `haiku`, `claude-opus-5-6`, `claude-sonnet-5-6`, `claude-fable-5-2`, `claude-fable-5-1`, `claude-opus-5`, `claude-opus-4-8`, ... | Override model for this turn |
| `--backend` | A backend id: `anthropic`, `codex`, `ollama`, `openai-api`, ... (Settings > Agents and providers) | Agent backend for this turn. Without `--model`, the backend's default model is used. Omit to use the app's default backend |
| `--plan` / `--no-plan` | — | Plan mode (read-only until approved) |
| `--thinking` / `--no-thinking` | — | Extended thinking |
| `--fast` / `--no-fast` | — | Fast mode (built-in support: Fable 5.2, Opus 5.5, Opus 5, Opus 4.8) |
| `--effort` | `low`, `medium`, `high`, `xhigh`, `max` | Reasoning effort (`xhigh` requires Opus 4.7+, Fable 5+, or Sonnet 5+) |
| `--chrome` / `--no-chrome` | — | Chrome browser tool |
| `--disable-1m-context` | — | Suppress Max-plan auto-upgrade to a 1M context window |
| `--permission` | `readonly`, `standard`, `full`, `review` | Permission level. `review` is the read-only profile factory reviewers use; an unknown value falls back to `readonly` |

## Resolving pending controls

Plan mode and AskUserQuestion produce **pending controls** — the agent pauses and waits for a human (or another script) to respond. Resolve them from the terminal:

```sh
# Answer an AskUserQuestion request
owlroom chat answer <session-id> <tool-use-id> \
  --answers-json '{"Which library should we use?":"date-fns"}'

# Approve a plan
owlroom chat approve-plan <session-id> <tool-use-id>

# Deny a plan with feedback
owlroom chat deny-plan <session-id> <tool-use-id> \
  "Use middleware composition instead of inheritance"
```

`tool_use_id` is in the `pending_controls` field of `chat show` output. See [Plan mode](plan-mode.md) for the workflow context.

## Repositories

```sh
owlroom repo list           # Registered repositories
owlroom repo list --json
```

The GUI is the canonical registration surface today. Use `repo list` to map between repository IDs (used by `workspace create`) and human-readable names.

## Pull requests

`pr` is a friendly shortcut over the active SCM provider plugin (typically `scm-github`). It resolves the workspace's branch and SCM provider automatically.

```sh
owlroom pr list --workspace <workspace-id>             # PRs for this branch
owlroom pr list --workspace <workspace-id> --all       # Every open PR in the repo
owlroom pr show <number> --workspace <workspace-id>
```

Set `OWLROOM_WORKSPACE_ID` to skip the `--workspace` flag.

If no SCM provider matches the repository's remote, the command exits with a helpful message — usually because the corresponding CLI (`gh`) is missing or the plugin is disabled.

## Plugins

The generic `plugin` surface lets scripts list discovered plugins and invoke any declared operation directly. Friendly per-kind shortcuts (`pr list`) are layered on top.

```sh
owlroom plugin list                                    # Loaded plugins, kind, CLI status
owlroom plugin invoke github list_pull_requests \
  --workspace <workspace-id> \
  '{"branch":"feature/x"}'
```

The third positional argument is JSON passed verbatim as the operation's args. Defaults to `{}`.

## Batch fan-out

The flagship use case for the CLI: a phase-of-work plan that creates N workspaces and dispatches a prompt to each.

```sh
owlroom batch validate plan.yaml    # Lint without creating
owlroom batch run plan.yaml         # Create workspaces + dispatch prompts
```

Manifest schema (YAML or JSON):

```yaml
repository: my-repo            # Name or id
defaults:                      # Applied to each workspace before per-workspace overrides
  model: sonnet
  plan: false
workspaces:
  - name: builtins-tsx
    prompt_file: ./prompts/43-builtins.md
  - name: shell-rs
    prompt: |
      Implement issue #42 ...
    model: opus                # Per-workspace override
  - name: validator
    prompt: "Add input validation tests"
    plan: true
    permission: standard
```

`prompt_file` paths are resolved relative to the manifest's directory. `validate` catches duplicate names, missing prompts, prompt-file paths that don't exist, and invalid workspace names.

## Scheduled routines

`routine` manages native cron-style scheduled prompts that fire through a chat session:

```sh
owlroom routine list                                          # Wakeups + routines
owlroom routine create <session-id> "0 9 * * 1-5" "Check open PRs" --name weekday-prs
owlroom routine create <session-id> "30 14 28 2 *" "Review the checklist" --once
owlroom routine create --new-session <workspace-id> "0 9 * * 1-5" "Check open PRs"
owlroom routine create --new-workspace <repo-id> "0 9 * * 1-5" "Triage new issues" --backend anthropic --model opus
owlroom routine run weekday-prs                               # Fire immediately by id or name
owlroom routine pause weekday-prs                             # Stop firing until resumed
owlroom routine resume weekday-prs                            # Re-arm (also clears auto-disable)
owlroom routine delete weekday-prs                            # Delete by id or name
```

`routine create` accepts literal prompts, `@file` prompts, and `-` for stdin, matching `chat send`. Use `--new-session` to target a workspace (fresh session per run) or `--new-workspace` to target a repository (fresh worktree workspace and session per run). See [Agent scheduling](agent-scheduling.md) for the cron semantics.

## Artifacts

`doc` publishes HTML files as [artifacts](documents.md), searches them, and sets their status and metadata:

```sh
owlroom doc publish report.html --title "Nightly flake report" --tag ci   # New artifact (v1)
owlroom doc publish report.html --id <id> --summary "Tuesday run"        # New version of one
owlroom doc publish report.html --id <id> --base-version 3               # Only if v3 is still current
owlroom doc search flake --tag ci                                        # id, version, title, tags
owlroom doc search --decisions sqlite --status accepted                  # Decision blocks, newest first
owlroom doc meta <id> --status in-review --reviewer Sam --for "Platform team"
owlroom doc meta <id> --link url:https://example.com/spec:Spec --supersedes <old-id>
```

`meta` sets `--status` (`draft` or `in-review`; `accepted` is only recorded as proposed, because only you accept an artifact, in the app), `--author`, `--for`, `--reviewer` and `--link` (repeat each for several; given at least once, they replace the list) and `--supersedes`. A link is `kind:target[:label]` with `kind` `document`, `workspace` or `url`; the label is what follows the last colon, unless that is a port or the `//` of a URL. An empty `--author`, `--for` or `--supersedes` clears it, and `--clear-reviewers` and `--clear-links` empty those lists. It follows the same rules as an agent's `doc_update_meta` (see [Status and metadata](documents.md#status-and-metadata)) and is refused while artifacts are switched off.

`publish` takes a UTF-8 file of up to 5,000,000 bytes and prints the id, version, `owlroom-doc://` address and any warnings. HTML that holds what looks like a secret is refused: nothing is saved, and the command exits with an error that names the kind of secret and its line. `--title`, `--description` and `--tag` apply to new artifacts only. `search` covers every repository and workspace; with `--decisions` it searches the decision blocks of every artifact's current version instead (`--status` narrows them by the artifact's status). Both fail with a message while artifacts are switched off or unavailable on the platform, except `search`, which keeps working when publishing is off. A paired remote device cannot call `doc` methods. See [Artifacts](documents.md#from-the-command-line) for the flags and exit behaviour.

## Factories

`factory` drives [Factories](factories.md): a lead agent working a backlog through worker and reviewer agents. Wherever a command takes `<factory>`, pass its id or its name; a name shared by two factories is refused with both ids. `--repo` likewise takes a repository id or name.

```sh
# Factories
owlroom factory list                                     # Table; --json for the raw list
owlroom factory show <factory>                           # Board, active runs, owner actions, decisions, spend
owlroom factory get <factory>                            # The stored factory row (settings, recipe) as JSON
owlroom factory create --repo <repo> --name "Login" --goal @goal.md \
  [--recipe-file recipe.json] [--max-workers 3] [--budget 25] \
  [--task "Add the form" --task "Add the API" | --tasks-file tasks.json] \
  [--delivery per-task-pr|integration-branch] [--integration-branch BRANCH] \
  [--permission open_prs --permission push_branches] \
  [--proposal <proposal-id>] [--source-chat <chat-session-id>] [--draft] [--validate]
owlroom factory estimate --repo <repo> --tasks N [--risky N] [--max-workers N]
owlroom factory link <factory> [--pr N] [--pr-url URL]
owlroom factory pause <factory>
owlroom factory resume <factory>                         # Also wakes the lead; starts a draft
owlroom factory complete <factory>
owlroom factory archive <factory> [--archive-workers]    # Worker branches are kept
owlroom factory settings <factory> [--name N] [--goal G] [--max-workers N] \
  [--budget USD | --clear-budget] [--recipe-file recipe.json] \
  [--permission P... | --clear-permissions]
owlroom factory roles <factory>                          # Recipe roles a run can use
owlroom factory usage <factory>                          # Spend and tokens by role and task
owlroom factory insights <factory>                       # Dashboard data as JSON: spend per run and hour, timeline
owlroom factory overview [--since RFC3339] [--text]       # Active and paused factories as JSON (default: since local midnight); --text prints one sentence each
owlroom factory portfolio [--since RFC3339]              # All-factories portfolio rows and inbox counts as JSON
owlroom factory review-loop <factory> <task> [--run-round|--accept|--take-over|--loop-file F|--clear-loop]   # A task's review rounds; the flags are the owner's
owlroom factory describe-review-loop "<description>" [--repo <repo>]   # Parse plain English into a review loop config
owlroom factory events <factory> [--after <id>] [--limit N]

# Proposals
owlroom factory proposal list <chat-session-id>          # Table of proposals in a chat; --json for raw records
owlroom factory proposal get <proposal-id>               # Print one proposal as JSON
owlroom factory proposal dismiss <proposal-id>           # Dismiss an open proposal (owner only)
owlroom factory proposal clear-refusal <chat-session-id> # Allow proposing again after a dismissal (owner only)

# Tasks and the backlog
owlroom factory task add <factory> "<title>" [--spec @spec.md] [--acceptance A]... \
  [--out-of-scope TEXT] [--risk routine|risky] [--depends-on <task>]... [--hot-file PATH]...
owlroom factory task update <task> [--title T] [same flags as add] \
  [--clear-acceptance] [--clear-depends-on] [--clear-hot-files]
owlroom factory task move <factory> <task> <stage> [--reason R]
owlroom factory task request-changes <factory> <task> --note "<what should change>"
owlroom factory task restart <factory> <task> --reason "<why>"
owlroom factory task block <factory> <task> "<reason>"
owlroom factory task unblock <factory> <task>
owlroom factory task link <factory> <task> [--issue N] [--issue-url U] [--pr N] [--pr-url U]
owlroom factory task story <task>                        # Task timeline (runs, reviews, events, decisions) as JSON
owlroom factory backlog reorder <factory> <task> <task>...

# Runs and reviews
owlroom factory run spawn <factory> <task> <role> [--reason R] [--risk R]... [--decided D]...
owlroom factory run resume <run> [--note N] [--findings-file findings.json]
owlroom factory run stop <run> [--reason R]
owlroom factory run nudge <run>                          # Check in on a silent run
owlroom factory run report <factory> <run>
owlroom factory run list <factory> [--task <task>]
owlroom factory review spawn <factory> <task> [--role <role>] [--risk R]... [--decided D]...

# Journal
owlroom factory decision add <factory> "<decision>" [--reason R] [--task <task>]
owlroom factory owner-action add <factory> "<what the owner should do>"
owlroom factory owner-action done <factory> <action-id> [--note N]
owlroom factory owner-action list <factory>
owlroom factory lesson add <factory> "<lesson>"
```

| Command | Notes |
|---|---|
| `show` | `--json` prints the raw status snapshot the lead reads. The table has a `Health:` line (for example `Health: waiting on you: 2 things, the oldest for 14m`). It marks a task `[stalled]` only for the no-run and silent-run causes. Any stall, including waiting on you or on a lease, has a line under its task (the cause, how long, and the suggested action, for example `no run for 12m (last run <run-id> failed); suggested: resume (or reassign, restart)`). It marks a silent run in the active-runs list with `[silent 14m]`, and adds a `Lead:` line when the lead's run is silent. The snapshot also carries each stall, the `silence_threshold_seconds` it used, and `never_started` for a draft. See [Stalled work](factory-oversight.md#stalled-work). |
| `create` | `--goal` and `task add --spec` accept literal text, `@file` or `-` (stdin), like `chat send`. Without `--recipe-file`, the repository's `.owlroom.json` recipe or the app's is used. |
| `create` | `--draft` creates the factory paused, with no brief sent and nothing running, until `owlroom factory resume` starts it (see [Drafts](factories.md#drafts)). `--delivery` chooses `per-task-pr` (default, one PR per task) or `integration-branch` (tasks land on one shared branch for a single PR), and `--integration-branch` sets a custom integration branch name (requires or implies `--delivery integration-branch`). `--proposal` accepts an open agent proposal, `--source-chat` attaches a chat's context to the lead's first brief, and `--validate` checks the setup without creating a factory. Against an older app that does not support those flags, the CLI refuses with `app_too_old` before sending anything. `--permission` grants a standing permission: `push_branches`, `open_prs`, `mark_ready`, `merge_after_approval` or `auto_approve_tasks`. Repeat it for more; all are off unless granted. `--task` takes titles only; use `--tasks-file` for a JSON array of structured task definitions (`title`, `spec`, `acceptance`, `out_of_scope`, `risk`, `depends_on_index`, `hot_files`). |
| `estimate` | Estimates cost and wall-clock time for `--tasks N` (`--risky`, `--max-workers`) from the repository's finished factory tasks (`null` until there is enough history). |
| `portfolio` | Prints all-factories portfolio rows and inbox counts as JSON (`--since` defaults to local midnight). |
| `proposal` | `list <chat-session-id>` shows proposals made by `propose_factory` in a chat; `get <id>` prints one as JSON; `dismiss <id>` and `clear-refusal <chat-session-id>` are owner-only. |
| `describe-review-loop` | Parses a natural-language review loop description into a structured loop config without saving (`--repo` optionally resolves role names from that repository's catalog). |
| `task story` | Prints a task's story (runs, reviews, events and decisions) as JSON. |
| `link` | Links a factory to its single pull request (`--pr` and/or `--pr-url`) in integration-branch delivery mode. When `--pr` is omitted and `--pr-url` ends in `/pull/N` or `/merge_requests/N`, the PR number is extracted automatically. |
| `resume` | Resumes a paused factory and wakes its lead. On a draft that was never started, the first `resume` is the start: it sends the lead its brief. |
| `create`, `settings` | `--budget` must be a finite amount, zero or more; `nan`, `inf` and negative values are refused. |
| `settings` | Only the flags you pass change. `--clear-budget` removes the spend limit. `--permission` replaces the standing permissions with the named ones, and `--clear-permissions` revokes all standing permissions. |
| `task update` | Each flag replaces that field; a repeatable flag (`--acceptance`, `--depends-on`, `--hot-file`) replaces the whole list, and `--clear-acceptance`, `--clear-depends-on`, `--clear-hot-files` empty it. |
| `task add` | Run in your own terminal on an active factory, it wakes the lead to look at the new task (one lead turn; tasks added close together share it). Run inside an agent session, it does not. |
| `decision add` | `--task` ties the decision to a task of that factory, so it shows in the task's side panel; a task of another factory is `not_found`. |
| `task restart` | Starts a task over: clears its workspace link and returns it to `backlog`, so the next implement run gets a fresh workspace from the base branch. The old workspace and its branch are kept (one still active is archived). An old workspace that is active is archived, which stops any agent or chat running in it. Refused while a run on the task is unfinished (`task_has_active_run`), unless the factory is active (`factory_not_active`), and with `task_restart_refused` while its review round is open, for a `done` task, and for a backlog task with no workspace. Run inside an agent session it is also refused (`task_restart_refused`) for a task you approved. See [Starting a task over](factories.md#starting-a-task-over). |
| `settings` | At the budget the lead is no longer woken; raising `--budget` above the spend, or `--clear-budget`, delivers what was held. See [When the budget is reached](factories.md#when-the-budget-is-reached). |
| `task move` | Stages: `backlog`, `in_flight`, `in_review`, `awaiting_approval`, `done`. |
| `task request-changes` | Only for a task in `awaiting_approval`: closes its open approval request, records the note (at most 2,000 characters; `@file` or `-` for stdin) and wakes the lead. Otherwise `not_awaiting_approval`. |
| `backlog reorder` | Name every backlog task, first to last. |
| `run spawn` | `<role>` is a recipe role id from `factory roles`, such as `implement-routine`. |
| `run resume` | Starts a fix round on a settled worker run. `--findings-file` is a JSON array of blocking findings, each `{"path", "line", "scenario", "fix"}` (`line` may be `null`). |
| `run nudge` | Steers a short check-in into a silent run's running turn, at most once per silence. Refused with `run_not_steerable` unless the run has a turn in progress in a persistent Claude Code or Codex session, and with `run_not_silent` when the run is not silent (recent output, waiting on its own background task, or an inactive factory). A second nudge in the same silence returns `sent: false`. Not owner-only. See [Stalled work](factory-oversight.md#stalled-work). |
| `overview` | `--since` counts spend since an RFC 3339 time. `--text` prints, for each active or paused factory, its health and how many things need you, then the total waiting on you across every factory. `--json` wins over `--text`. See [Health](factory-oversight.md#health). |
| `review-loop` | With no flag, prints the task's review rounds as JSON. `--run-round`, `--accept` and `--take-over` answer a loop that stopped to ask; `--loop-file` gives the task its own loop from a JSON file of `review.loop` fields, and `--clear-loop` removes it. The flags are exclusive and owner-only. Refused by an older app. See [Factory review loops](factory-review-loops.md#when-the-loop-asks-you). |
| `run stop` | Settles the run as stopped, then stops its agent. The lead's run ends only with its factory. |
| `events` | Oldest first. Without `--after`, the newest `--limit` events (default 200, at most 500). |
| `owner-action list` | Open actions, newest first, from the status snapshot (at most 100). |

Every other `factory` command prints the JSON the app returns. When the app refuses, the CLI prints the reason and exits with status 1; with `--json` it also prints a `{"code", "message"}` object on stdout, so scripts can branch on `code` (for example `not_found`, `factory_has_active_runs`, `illegal_stage_move`). The CLI's own errors carry a code too: an unknown `<factory>` or `--repo` gives `not_found`, a shared name or bad input (nothing to change, an unreadable or non-JSON file) gives `invalid`, and `app_not_running` means the desktop app is not open. An app too old for factories answers with a message saying so.

### Owner-only commands

Some factory commands are the owner's: `owner-action done`, `task request-changes`, `task move … done`, `complete`, `archive`, `proposal dismiss`, `proposal clear-refusal`, and `settings` changes to `--budget`, `--clear-budget`, `--max-workers`, `--recipe-file`, `--permission` or `--clear-permissions`; `review-loop` answers (`--run-round`, `--accept`, `--take-over`); and `review-loop` changes (`--loop-file`, `--clear-loop`). When the CLI runs inside an agent session (`OWLROOM_SESSION_ID` is set, as it is for every agent Owlroom runs), these exit with status 1 and `{"code": "owner_only", "message": "this action is the owner's; ask them in the factory's owner actions"}` before contacting the app. Everything else, such as `show`, `task add`/`update`, `run spawn`, `run nudge`, `review spawn`, `decision add` and `owner-action add`, stays available to agents.

Agents propose and people start, so creating a factory (`create`) and the first start of a draft (`resume`) are the owner's as well. The CLI does not stop them: the app does, and answers `agent_cannot_start_factory`, whose message points the agent at the `propose_factory` tool. Resuming a factory that is already started is unchanged.

From an agent session, the CLI also sends `caller_session_id` with every `factory_*` call, including `owlroom rpc factory_*`, and the app refuses the same owner-only calls when it is present. This is a guardrail that stops a lead approving its own work by shelling out, not a security boundary: a process can unset the variable or leave the parameter out. Workspace terminals do not set `OWLROOM_SESSION_ID`, so the owner's commands work there.

## Tracking agent runs from scripts

A chat's agent often shells out to other agents: a review script that runs `claude -p`, `codex exec` and `cursor-agent` for many minutes shows up in the chat as a single Bash command. Wrap each of those commands in `owlroom agent run` and Owlroom records it as a child run of the chat, with its command, the agent CLI it runs, its output log and how it ended.

```sh
owlroom agent run [--name <label>] -- <command> [args…]
owlroom agent report [--id <run-id>] <summary…>
```

Example `review.sh`, run by the chat's agent:

```sh
#!/bin/sh
set -e
owlroom agent run --name "claude review" -- claude -p "Review the diff on this branch" > claude.md
owlroom agent run --name "codex review" -- codex exec "Review the diff on this branch" > codex.md
```

Inside a wrapped command, report a one-line summary for its run (the run id comes from `OWLROOM_CHILD_RUN_ID`):

```sh
owlroom agent report "3 blocking findings, 5 nits"
```

How `agent run` behaves:

- **Transparent.** stdin, stdout and stderr pass through byte for byte, so redirects and pipes see exactly the command's output. The exit code is the command's; a command killed by a signal exits with 128 + the signal number, as in a shell.
- **Tracked only inside a chat.** Tracking needs the chat identity Owlroom gives its agent processes (`OWLROOM_CHAT_SESSION_ID` and `OWLROOM_CHILD_AUTH`, inherited by their shell commands) and a running desktop app. Without them (a plain terminal, CI, the integrated terminal, an older Owlroom, or more than 64 open runs in one chat) the command just runs, with no extra output.
- **Log.** stdout and stderr are also copied to `child-runs/<run-id>.log` in the Owlroom data directory. The log keeps the newest 16 MiB, and is deleted together with its run (when the chat's workspace or repository is deleted).
- **Stopping.** The launcher checks every 2 seconds whether Owlroom asked the run to stop. If so it sends SIGTERM to the command and every process it started, waits up to 5 seconds for them to exit, sends SIGKILL to any that remain, and records the run as stopped. Before the SIGKILL it checks each process's start time, so a process ID that the system handed to an unrelated new process during those 5 seconds is left alone. On Windows the command runs in a Job object, and stopping ends every process in it at once (with no grace period).
- **Signals.** SIGINT, SIGTERM and SIGHUP sent to the launcher are passed on to the command, and the launcher waits for it to exit. The command stays in the launcher's process group, so anything that stops the whole group (Ctrl+C in a terminal, a tool timeout) reaches it too. When the launcher runs in the foreground of a terminal, it doesn't pass on SIGINT, because the terminal's Ctrl+C has already reached the command; a command that treats a second Ctrl+C as "abort now" gets only one. In that situation, a `kill -INT` aimed at the launcher alone doesn't reach the command either; use SIGTERM.
- **If the launcher is killed.** On macOS and Linux the command shares the launcher's process group, so a supervisor that kills the group kills both. On Windows the Job object ends the command and everything it started when the launcher process dies. When a run ends normally, processes the command left running in the background keep running on every platform.
- **Progress summaries.** When the command prints Claude Code `--output-format stream-json`, Codex `exec --json`, or Antigravity `--output-format stream-json` / `--output-format json` output, the run's summary follows it: the number of tool calls and the current step (for example `12 tool calls · editing src/foo.rs`), then the first line of the agent's final answer, or of its error. The summary is updated at most every 5 seconds, plus once at the end, and is limited to 512 characters. It shows tool names, file paths and program names, but never command arguments. Output is still passed through unchanged. Plain-text output produces no summary, so a script's own `agent report` lines are left as they are. If a command both prints agent JSON on stdout and calls `agent report`, the automatic summary replaces the reported one.
- **Labels.** `--name` is shown for the run. The agent CLI (`claude`, `codex`, `agy`, `gemini`, `cursor-agent`, `copilot`) is detected from the command. Long names and commands are shortened to fit.

`agent report` exits 0 in every case. Outside a tracked run it does nothing; if Owlroom rejects the summary it prints a one-line note on stderr.

## Escape hatch: raw RPC

For methods that don't have a typed subcommand yet:

```sh
owlroom rpc list_workspaces
owlroom rpc create_workspace '{"repo_id":"…","name":"my-task","preserve_name":true}'
owlroom rpc create_review_workspace '{"repo_id":"…","number":42}'
```

`create_review_workspace` opens a [review workspace](project-view-issues-prs.md#review-workspaces) ([read-only, with exceptions](project-view-issues-prs.md#exceptions)) for a pull request and starts the review. It uses the repository's [review prompt and model](per-repo-settings.md#pull-request-reviews). Optional `prompt`, `model` and `backend_id` replace them for this review (`prompt` takes the same variables), `effort` sets the reasoning effort, `note` adds text after the prompt, and `skip_setup` leaves the setup script out. Pass `input_values` if the repository has [required inputs](required-inputs.md). The result's `setup_skipped` says whether the repository has a setup script that wasn't run; `prompt_source` says where the prompt came from (`settings` for your own, `repo` for `.owlroom.json`, `default`, or `request` for the one you passed), and `model` and `backend_id` what the review runs on (`null` for the default). These three are `null` when nothing was started, because a review or other work was already running in the workspace (`outcome` is `already_running`). Calling it again for the same pull request reuses the workspace.

Use `owlroom capabilities` to see the full method list.

## Environment variables

| Variable | Purpose |
|---|---|
| `OWLROOM_WORKSPACE_ID` | Default `--workspace` for `pr` and `plugin invoke` |
| `OWLROOM_CHAT_SESSION_ID`, `OWLROOM_CHILD_AUTH` | Set by Owlroom on its agent processes; `agent run` and `agent report` use them to attribute runs to the chat |
| `OWLROOM_CODE_UNTRUSTED` | Set to `1` by Owlroom in a workspace holding [code from a fork](untrusted-code.md) that you have not allowed |
| `OWLROOM_CHILD_RUN_ID` | Set by `agent run` on the wrapped command; the default `--id` for `agent report` |

## See also

- [Batch manifests in practice](parallel-agents.md) — using the CLI to fan out a phase plan
- [Artifacts](documents.md) — what `doc publish`, `doc search` and `doc meta` work on
- [Plan mode](plan-mode.md) — context for `chat answer` / `chat approve-plan` / `chat deny-plan`
- [SCM providers](scm-providers.md) — the providers `pr` resolves through
