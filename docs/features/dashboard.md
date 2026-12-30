# Dashboard

The Dashboard is the first thing to open when several sessions run at once. It answers one question: which session needs you now? Open it with **Dashboard** at the top of the sidebar.

It lists sessions of every agent (Claude, Codex, Antigravity and others) on this machine and on each [connected machine](remote-workspaces.md). On another machine you see its Claude sessions only while [Remote](working-together.md) is on for them.

## Counts

The numbers at the top count your sessions. Click one to show only those sessions in the list, and click it again to show all.

| Number | Counts |
|---|---|
| **Open** | All sessions that have something to report |
| **Needs you** | Waiting for your answer, a permission or a plan review |
| **Running** | Working on a prompt |
| **Done** | Finished, and you haven't looked yet |
| **Failed** | Ended with an error |

## Sessions

The list scrolls by itself, so the counts above it and the usage below it stay in view. Each session is one line: its state, its name, what it does or waits for, who is in it, the branch, the lines changed, the time since the last change and the cost. A column that has nothing to say is left out.

The dot has the same colours as in the sidebar:

| Dot | Meaning |
|---|---|
| Red | Ended with an error |
| Yellow | Needs your answer, a permission or a plan review |
| Purple | You were tagged |
| Grey | Running, or a helper that it started still is |
| Grey ring | Only a command that it started still runs, like a server |
| Blue | Finished, and you haven't looked yet |
| None | Nothing new |

- **Needs you** is the first group. Each row says what the agent wants, for example "Wants to run: npm test", and how long it has waited. You answer in the session, not on the Dashboard. The group is hidden when nothing waits.
- **Search** by name, branch, project or machine.
- **Group by** project, status, machine or none. **Machine** appears when another machine is connected. Click a group's header to fold it.
- **Order**: sessions that need you, then running, done, failed and idle, the newest first. While your pointer is on the list, no row moves. The new order comes when you leave it.
- **Names**: a session without a name shows the first words of its first message, or the time it was opened.
- **Cost** is known for a copy of the project, not for each session in it. It stands beside one session of each copy.

Click a row to open its session. The **...** button and a right-click show its actions: **Open**, **Rename** and **Stop**. Claude sessions also have **Restart** and, on your own machine, **Turn on Remote** or **Turn off Remote**.

### Not running

Copies of a project without a running session are at the end of the list under **Not running**, with the age of the oldest one. [Sleeping](many-sessions.md#sleep) ones are there too. The group is folded while sessions are open. Click one to open it.

## Factories

If a [factory](factories.md) is active or paused, a tile below the usage shows how many are running, how many tasks wait for approval, and what they spent today.

## Usage

Below the list is the usage for **Today**, **7 days** or **30 days**: sessions, success rate, commits, churn, cost and tokens, plus how much of your plans is left. Click its title to fold it. Charts and the usage of each model are further down under **Analytics**. Click it to open it.

Claude sessions are counted after each turn. Their cost is an estimate from public list prices, not what your plan charges. See [Usage and metrics](usage-and-metrics.md).
