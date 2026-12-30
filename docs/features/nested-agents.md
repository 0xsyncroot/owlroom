# Nested agents

> [!NOTE]
> **Launched agents** works for every agent, also in a [Claude session](claude-sessions.md#what-claude-sessions-do-not-use). **Running under this chat** covers only agents other than Claude, such as Codex.

A chat's agent often shells out to other agents. A review script might run `claude -p`, `codex exec` and `cursor-agent` one after another for many minutes, and in the chat that shows up as a single Bash command. Owlroom gives you two views of that work in the **Overview** tab of the right panel:

- **Launched agents** lists the runs a script registered with `owlroom agent run`, with their status, exit code, latest summary and log, and lets you stop one. It sits with the other agents, above the processes.
- **Running under this chat** shows every process the agent has started, live, with no setup. It follows the workspace's background **Processes**.

## Running under this chat

While the selected chat has a running turn or a background task, **Running under this chat** lists the agent's descendants, refreshed about every three seconds and indented under their parent. Each row shows the running status glyph, the command line, how long it has been running, and below it the process name and PID. Agent CLIs Owlroom recognises (Claude, Codex, Antigravity, Gemini, Cursor Agent, Copilot) are named in that line. Nothing is saved; the list clears when the agent goes idle.

When an agent CLI or a launched run is among them, the list shows only those processes, what they started, and the processes that started them (for example `zsh` → `make review` → `claude`). Other processes, such as a Claude session's MCP servers, are collapsed behind **Show all processes**; select **Show agents only** to collapse them again.

The process of a running `owlroom agent run` is shown under its run's name, marked **Run**, with the agent it started nested below.

See [Task history](task-history.md#running-under-this-chat) for the platform limits of this view.

## Launched agents

Runs registered with `owlroom agent run` appear under **Launched agents** in the chat that started them, oldest first. Each row shows:

- a status glyph, then the run's `--name`, or its command when it has no name (hover the name for the full command)
- the latest summary the run reported with `owlroom agent report`
- its status: **Running**, **Completed**, **Failed**, **Stopped**, or **Lost**, then how long it ran, its exit code once it has finished, and the agent CLI it runs when Owlroom recognises it
- the path of its output log, with a button to copy it
- a stop button at the end of the row while it runs

**Lost** means the launcher went away without reporting how the run ended, for example because it was killed or Owlroom was restarted while it ran. Owlroom checks open runs when you open **Overview**, and every 15 seconds while **Overview** is open and a run is still running. Lost is Owlroom's inference: if the launcher was in fact still running and later reports how the run ended, the run shows that status instead.

Runs are saved with the chat, so finished runs stay listed after the agent goes idle and after a restart. Archiving a chat keeps its runs and logs, so a restored chat still has them. Deleting the chat's workspace or repository deletes its runs and their log files; any log left behind (for example one Windows still had open) is removed the next time Owlroom starts.

### Stopping a run

Select the stop button (the square at the end of a running row). Owlroom asks the run's launcher to stop; it does not signal any process itself. Within about two seconds the launcher terminates the command and everything it started, gives them up to five seconds to exit, then kills what remains. While that happens the row reads **Stopping…** and the button is disabled, and the run ends as **Stopped**.

## The launcher

Wrap each agent command in a script with `owlroom agent run`:

```sh
owlroom agent run [--name <label>] -- <command> [args…]
owlroom agent report [--id <run-id>] <summary…>
```

The launcher passes input, output and the exit code through unchanged, copies the output to the run's log, and records the run in the chat. Outside an Owlroom chat, or when the desktop app is not running, the command just runs, so scripts work the same everywhere. See [Tracking agent runs from scripts](cli-client.md#tracking-agent-runs-from-scripts) in the CLI reference for its full behaviour, including logs, signals and limits.

## Environment variables

| Variable | Set by | Purpose |
|---|---|---|
| `OWLROOM_CHAT_SESSION_ID` | Owlroom, on the chat's agent process | ID of the chat; inherited by the agent's shell commands |
| `OWLROOM_CHILD_AUTH` | Owlroom, on the chat's agent process | Credential that lets commands in this chat register runs. Valid only for this chat and only until Owlroom quits. Never shown or stored. |
| `OWLROOM_CHILD_RUN_ID` | `owlroom agent run`, on the wrapped command | ID of the run; the default for `owlroom agent report --id` |

Claude Code and Antigravity (`agy acp`) shell commands inherit the first two. Codex receives them through `shell_environment_policy.set` on each Codex thread, never on its command line. See [Settings](settings.md#environment-variables) for details.

## Example: a multi-agent review

A `review.sh` that asks three agents to review the branch in parallel, then merges their reports:

```sh
#!/bin/sh
prompt="Review the diff against main. List blocking issues first."
owlroom agent run --name "claude review" -- claude -p "$prompt" > review-claude.md &
owlroom agent run --name "codex review" -- codex exec "$prompt" > review-codex.md &
owlroom agent run --name "cursor review" -- cursor-agent -p "$prompt" > review-cursor.md &
wait
owlroom agent run --name "merge reviews" -- \
  claude -p "Merge review-claude.md, review-codex.md and review-cursor.md into one review." > review.md
```

Ask the chat's agent to run `./review.sh` (or a `make review` target that calls it). While it runs, **Launched agents** shows the four runs as they start and finish, **Running under this chat** shows each one's process under its run name, and the stop button cancels one reviewer without stopping the others. A reviewer can post progress from inside its own command with `owlroom agent report "3 blocking findings"`.

## Limits

- **Antigravity terminal sandbox:** `agy acp` forwards `OWLROOM_CHAT_SESSION_ID` and `OWLROOM_CHILD_AUTH` to its shell commands, but when Antigravity's terminal sandbox is active (for example with `enableTerminalSandbox: true` in `~/.gemini/antigravity-cli/settings.json`), the sandbox blocks access to Owlroom's data directory and IPC socket, so `owlroom agent run` degrades to running the command untracked. Run the script unsandboxed (for example in Full access mode, with `BypassSandbox`, or with an `unsandboxed(owlroom …)` rule) to record runs.
- **Integrated terminal:** Owlroom's terminal tabs do not get the chat's identity, so `owlroom agent run` typed there runs the command without recording it.
- **Shared desktops:** paired clients see running processes (names and agent labels only) and launched runs, and can stop a run. A paired client sees only the program a run started (for example `claude`), never its full command line, and not its log path; both stay on the shared machine.
- **Standalone servers:** a standalone server reports no running processes, and its chats can't record launched runs.
- **Windows:** the process view shows program names only, and a stop kills the run's process tree at once, with no grace period.
