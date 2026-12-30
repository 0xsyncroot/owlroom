# Task history

> [!NOTE]
> The task list, subagents and background processes on this page come from agents other than Claude, such as Codex, and from Claude chats of earlier versions. In a [Claude session](claude-sessions.md#what-claude-sessions-do-not-use) the [**Overview**](claude-sessions.md#the-right-panel) shows Claude's task list, its background tasks and [launched agents](#launched-agents).

Agents often rewrite their task list as work shifts. Owlroom keeps the latest checklist visible while preserving earlier runs in the right panel's **Overview** tab.

## Current tasks

Open the right panel and choose **Overview**. For a Claude session, **Tasks** shows four lines around the task in progress, with a button for the rest. For other agents, the **Current** section shows the selected chat session's active task list, including status updates from Claude's task and todo tools and Codex's `update_plan` snapshots. When Codex includes a plan explanation, Owlroom shows it above the checklist.

The tab badge counts every task the panel would surface — the active checklist plus any subagent buckets plus every task across archived history runs — so a workspace with older task lists still signals that there is task context to review.

## Following the active task

As an agent works through a long checklist, Owlroom keeps the **currently-active task** scrolled into view — the task that is `in_progress`, or the next `pending` one if none is in progress. When the agent moves on, the list follows the new active task with a smooth scroll so you never have to chase active work down a long list.

Auto-follow yields the moment you scroll the list yourself — wheel, trackpad, scrollbar, or keyboard. The list then stays exactly where you put it even as new task transitions arrive, so you can read **History** without being pulled away. A **Jump to current** pill appears at the bottom of the list whenever the active task is off-screen; click it to scroll back to the active task and re-enable auto-follow.

Like every other scroll surface in Owlroom, the Overview does not elastic-bounce at its top and bottom edges.

## Processes

When the agent starts background commands in the workspace, **Processes** in the **Overview** tab lists them, newest first, below the agents (launched agents, subagents and teammate lanes) and above **History**: the command, a status glyph, how long ago it started, and the agent's summary of the task. Only commands the agent runs in the background appear here; its quick foreground commands still show their output in the Owlroom terminal tab but aren't listed. Click a process to open its terminal tab. Owlroom does not record process IDs or exit codes, so neither is shown.

## Subagent tasks

A delegated agent appears in **Overview** even when its assignment needs no checklist. While the chat waits on sub-agents, the pane is headed **Waiting on N agents**, with a line of totals (running, done, plus failed/stopped when present, and tokens). Each agent shows its status glyph, title, elapsed time, model chip and type, how long ago it last reported (or **quiet 74s** after a minute of silence), what it is doing now in plain words, and a stop button while a background task is running. Select an agent to switch back to the chat tab if needed, expand its row (and any collapsed group), scroll it into view, and briefly highlight it. Open the agent summary in chat to see the workers, their latest status, and any results or milestones they reported. A child can continue running after the parent answers. While background agents, live Codex/ACP workers, or a workflow keep working after the parent's turn has ended, the workspace's sidebar row, its dashboard card and the chat's tab show the running glyph, and an unread reply waits behind it, until the last one finishes or is stopped. Background commands on their own don't count, so a dev server left running doesn't make a workspace look busy. The stored status is the last observation Owlroom received.

- **Claude Code** supplies agent lifecycle events and can show nested tool activity and checklists.
- **Codex** identifies each worker by its thread. Spawning or waiting on several workers can update each one independently.
- **Antigravity** can expose a delegation without a child conversation ID. In that case Owlroom shows **Delegated**. The launch call returning only confirms the handoff.

An agent can report a milestone, a blocker, or a result through Owlroom. A reported result and the provider's completion state appear separately. Reopening the chat or reconnecting to a shared desktop reloads the saved run details. A standalone server records the Claude lifecycle events it receives. Owlroom’s MCP reporting tool and the Codex and Antigravity harnesses are available on desktop hosts.

When Codex workers ask questions or request approval, each request has its own card in the parent chat. You can answer them in any order, including after the parent turn ends.

## Running under this chat

While the selected chat has a running turn or a background task, **Overview** shows a **Running under this chat** section after **Processes**: every process the agent has started, refreshed about every three seconds. This includes the shells behind its commands and anything those start, such as a `make review` that runs `claude -p` or `codex exec`. Each row shows the running status glyph, a shortened command line (hover for the full one), how long it has been running, and below it the process name and PID. Children are indented under their parent. Agent CLIs that Owlroom recognises (Claude, Codex, Antigravity, Gemini, Cursor Agent, Copilot) are named in that line.

The list reflects what is running right now and is not saved. It disappears when the agent goes idle, and it is empty when nothing has been started. It works for Claude Code, Codex, and Antigravity chats. When an agent CLI or a [launched agent](#launched-agents) is running, the list shows only those, what they started, and the processes that started them; other processes, such as a Claude session's MCP servers, are collapsed behind **Show all processes**.

- **Windows:** command lines are not read, so rows show the program name only, and agent CLIs started through Node (for example `node codex.js`) are not labelled.
- **Shared desktops:** paired clients see the process names and agent labels but never the command lines, which can contain secrets. A standalone server does not report running processes yet.

## Launched agents

Scripts can register the agents they start with `owlroom agent run`. Those runs appear under **Launched agents**, above the subagents, with their status, exit code, latest summary and log path, and a stop button while they run. See [Nested agents](nested-agents.md) for the launcher, the stop behaviour and an example.

## Sibling sessions

TeamCreate teammates run as **sibling chat sessions** in the same workspace. Expand a worker in **Overview** and select **Open teammate tab** to visit its linked session when available. While a teammate's agent is still running, that session's live tasks (and its own subagents) appear as a dedicated lane in the Overview tab, with the session's name and the running glyph. Only after the teammate goes idle do its leftover tasks graduate into **History** under the session's name.

The right panel remembers which tab (**Overview**, **Files** or **Changes**) you last selected for each workspace. Switching to a different workspace and back leaves your tab choice intact — every workspace returns to exactly where you left it. It starts on **Overview** and never changes the tab by itself. Restarting the app resets all workspaces to **Overview**.

## Historical runs

When Claude replaces a checklist with a materially different one, Owlroom moves the previous checklist into **History**. Codex plan updates are also full snapshots, but status-only updates to the same step list stay in **Current** so normal progress does not flood history; a materially different `update_plan` checklist archives the previous plan run. Runs are grouped by chat session and start collapsed so the current work stays easy to scan.

Each run header shows the run number and completion count. Expand a run to see the final saved checklist snapshot, including completed and pending items. Archived chat sessions are included and labeled so long-running workspace history stays available even after you clean up old tabs.

Task history is derived from the saved conversation and tool activity for the workspace. It survives app restarts, but clearing, deleting, or rolling back the underlying chat history also changes the derived task history.
