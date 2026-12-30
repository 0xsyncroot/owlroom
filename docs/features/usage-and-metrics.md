# Usage and metrics

Owlroom has three views of usage. They do not cover the same agents:

> [!NOTE]
> **Claude sessions**
>
> The metrics below include Claude sessions. After each turn, Owlroom reads the token counts from Claude Code's own transcript on your machine and estimates the cost from public list prices, also if you have a plan. A model without a known price adds tokens but no cost. What a session used before you updated Owlroom counts once you open that session again. The composer meter covers only agents other than Claude. For a Claude session's own cost, type `/cost` or `/usage` in it.

1. **Composer usage meter** — small battery indicator next to the mic button in the chat composer. It shows the active session's provider: Codex or Antigravity plan quotas, or Owlroom's per-turn token records.
2. **Usage panel** — every provider's subscription limits in one place, independent of the open chat. Open it with **Usage** at the bottom of the sidebar, the command palette (**Open usage**), or the `/usage` slash command. The dashboard's **Plan usage left** row and the bars beside the footer's gauge button summarize the same data.
3. **Owlroom metrics** — local activity (sessions, commits, tokens, slash commands), shown under **Usage** on the [Dashboard](dashboard.md#usage). Computed from Owlroom's database; never sent off-machine.

## Composer usage meter

The composer indicator picks a data source per backend:

| Backend kind | Data source |
|---|---|
| Codex Native / Codex Subscription | Live Codex `account/rateLimits/*` quotas (Session 5h + Weekly) when available; falls back to local-aggregate tokens with a plain `Codex` label until the first rate-limits read lands |
| Antigravity | `agy -p /usage` quota windows (agy 1.1.11 or newer, cached 5 min); falls back to local-aggregate tokens |

Local-aggregate data comes from the `chat_messages.input_tokens` / `output_tokens` / `cost_usd` columns Owlroom already writes for every turn. Nothing leaves your machine for those backends.

## Usage panel

The Usage panel lists a card per provider you use:

| Provider | Shown when | What it shows | Source |
|---|---|---|---|
| Claude | Always | Plan and rate-limit tier, 5-hour session, weekly all-model, weekly Sonnet / Opus, any other per-model limit the API reports (for example weekly Fable), extra usage | Anthropic OAuth Usage API, cached 5 min (2-min backoff after a failed fetch) |
| Codex | Codex is enabled in **Settings > Agents and providers** | Plan, 5-hour session and weekly windows, credits | A short-lived `codex app-server` reads `account/rateLimits/read`; re-read when the panel opens if the last read is over 5 min old |
| Antigravity | Antigravity is enabled in **Settings > Agents and providers** | Quota windows and resets | `agy -p /usage --output-format json`, cached 5 min |

**Refresh** at the top of the panel re-reads Codex and Antigravity immediately; Claude data still honours its 5-minute cache. The panel never polls: Codex and Antigravity are only queried when you open it, open the dashboard (which shows the same data under **Plan usage left**), or press **Refresh**, because each read starts their CLI.

### Plan usage left on the dashboard

The dashboard's **Usage** section shows **Plan usage left** under the key numbers as a single row, with a part for each provider the Usage panel would list. Each shows the window you'll hit first (for example "18% left · Current week (Opus)") as a figure and a short bar, which turns amber at 40% left or less and red at 15% or less. Hover a provider to see all its windows. Click it, or **Open usage**, to open the Usage panel, which also shows Claude's extra usage and Codex credits. The row shows one age for the oldest reading, which turns amber when that reading is over an hour old.

The row reads usage the same way the panel does: when the dashboard opens, honouring the same 5-minute caches, and never on a timer. **Refresh** on the row re-reads Codex and Antigravity; **Open usage** opens the full panel.

Beside the icon of **Usage** at the bottom of the sidebar, a small bar per provider shows its tightest window from the last reading. Hover it for the figures. These bars never read usage themselves; they update when the dashboard row or the Usage panel does.

The Claude card needs a Pro or Max plan with standard login. Env-var auth tokens like `CLAUDE_CODE_OAUTH_TOKEN` lack the OAuth scopes the usage API needs. When the Claude Code credentials are missing or expired, the card shows the same sign-in flow as **Settings > Claude**. An [API key](authentication.md#use-an-api-key) has no plan limits, so with a key in use and no plan the card says that instead. To read usage, Owlroom reads the Claude Code OAuth tokens from the keychain / `.credentials.json` and calls the usage API that the Claude Code CLI uses. Owlroom never refreshes or rewrites those tokens, so it can't sign the `claude` CLI out; if the stored access token has expired, the card says so and updates after the `claude` CLI renews it. This endpoint is not part of Anthropic's documented public API; see [Anthropic's Consumer Terms](https://www.anthropic.com/legal/consumer-terms).

To manage extra usage on the Anthropic-hosted dashboard:

- Click **Manage** or **Enable** under **Extra usage** in the Claude card, or
- Use the `/extra-usage` slash command, which opens the panel and the dashboard.

Both deep-link to [claude.ai/settings/usage](https://claude.ai/settings/usage). The browser session uses your existing Anthropic login, not anything Owlroom is holding.

### Parallel agents and your plan

Owlroom can run multiple agents in parallel git worktrees, but [Anthropic's plan terms](authentication.md#parallel-agents-and-your-plan) treat Pro/Max usage as "ordinary, individual" use. Keep parallelism conservative (1–3 agents) unless you've moved to API-key billing.

## Owlroom metrics

The **Usage** section at the bottom of the [Dashboard](dashboard.md) shows your activity. It uses local data only.

### Time range

The range selector next to the **Usage** title switches between **Today**, **7 days** and **30 days** (the default). The stat tiles and their captions follow the range, as do the costs in the session list and **Top projects**. The 14- and 30-day sparklines, the heatmap and the active-session count always show their fixed windows. The choice lasts until you restart Owlroom.

### Key numbers

Six tiles summarise the selected range:

| Tile | Meaning |
|---|---|
| Sessions | Sessions started in the range, and how many are running now. |
| Success | Share of finished sessions that succeeded. For a Claude session, its last turn decides: it did not succeed if that turn failed, was stopped or was cut off. Closing an idle session changes nothing. |
| Commits | Commits authored across all workspaces, with a 14-day sparkline. |
| Churn | Lines added and removed across all workspaces. |
| Cost | Spend in the range, estimated from list prices for Claude sessions, with a 30-day sparkline and today's figure. |
| Tokens | Input, output and cached tokens. |

#### Tile details

Each tile opens a detail view: click it, or focus it and press **Enter** or **Space**. A small arrow at the end of the tile's caption marks it as clickable. The detail view shows:

- the tile's number, with a line or two of context;
- its own range picker (**Today**, **7 days**, **30 days** or **All**), which starts at the dashboard's range. Changing it inside the detail view leaves the dashboard's range alone;
- a **Split by** control (model, provider, project and so on, depending on the tile) and a daily chart stacked by that split, with a legend of totals. Click a day to filter the list below it;
- a list of sessions, each by its own name. Click a row to open that session. Columns that have no values for any session are left out;
- **Copy CSV**, which copies the rows shown in the list.

Press **Escape** or the close button to return to the tile you opened it from. A row whose workspace or chat no longer exists stays in the list but can't be opened; it says why under its name. If a row's chat was archived, opening it restores the chat first. Lists show at most 200 sessions; when more match, the count shows the full total and a note says the day and reason filters cover only the sessions listed.

**Success** shows the share of ended sessions that finished cleanly, with how many ended and how many are still running (running sessions aren't counted). The chart shows each day's rate, with the range's average as a dashed line; split by **Project**, each project's part of the bar is its share of that day's clean finishes. A day where sessions ended but none finished cleanly gets a short mark on the baseline, so it doesn't look like a day with no sessions. Below the chart are the sessions that didn't finish cleanly, with when each started and ended (clicking a day lists the sessions that started that day), and each repository's rate. Repositories that have since been removed are counted together as one "Removed project", in the chart and the list. Once Owlroom records why a session ended, a **Why** column, reason filters and a "Why sessions didn't finish" breakdown appear; until then they are left out rather than shown empty.

**Cost** shows spend per day split by model, provider, project or effort, the most expensive sessions, each project's share, and a note on how much was reported by the provider or estimated. **Tokens** shows the same for input plus output, by model, provider or project, and lists for each session its input, its output and how much of its prompts came from the cache. Tokens read from the cache or written to it are not in the total; a note gives their number. A session's row covers the whole range; clicking a day lists the sessions that used something on that day. Owlroom knows no model for deleted sessions and for turns from before it recorded one: these appear as **No model recorded**, with a dashed line on the chart where the recording begins. Split by effort, Claude sessions appear as **Not recorded**, because Claude Code's transcripts don't say which effort was used.

**Sessions** shows sessions started per day, split by **Project**, **Provider** or **Model**, and lists them newest first with their turn counts. Split by provider or model, each session counts once, under the provider or model its turns used most. Sessions Owlroom can't tie to their turns appear as **Unattributed**: sessions from before per-turn usage was recorded, sessions from deleted workspaces, and sessions whose chat has since moved to a new agent session (cleared, rolled back or switched harness).

**Commits** shows commits per day and **Churn** shows lines changed per day, each split by **Project** or **Workspace**. Unsplit, Churn stacks lines added over lines removed. Both list the sessions that made the commits, one row per session and day, with its commits and lines added and removed. Commits lists the newest first and Churn the largest first.

In all these views except Success, when a split has more than five parts, the largest keep their own color and the rest are counted together as **Other**.

### Factories tile

When at least one [factory](factories.md) is active or paused, the dashboard shows a **Factories** tile above **Usage**: how many factories are running, agents running now, tasks awaiting your approval, and spend today (since local midnight, "est." when part of it is estimated, a dash when nothing is priced). Each factory has a row that opens its board. With no active or paused factory the tile is not shown. Each factory's own dashboard is on its **Dashboard** tab.

### Per-workspace metrics

Each card under [**Not running**](dashboard.md#not-running) shows in its footer:

- Lines added and removed on the workspace's branch.
- Commit count on the branch.
- Input plus output tokens, when the underlying CLI emitted them.

Parts with nothing to show are left out.

### Analytics

The collapsible analytics section exposes:

- **Top projects**: sessions, commits, tokens and cost per project in the selected range, with a bar comparing each project's sessions to the busiest one. Projects with no activity in the range are left out.
- **Activity, last 13 weeks**: sessions per day, like GitHub's contribution graph, with today highlighted.
- **Turn histogram**: distribution of turn counts per session, with the median bucket.
- **Top slash commands**: the commands you use most. Under a range it lists commands used in that period, with their all-time counts.
- **Usage by model**: where tokens and money went, grouped by harness, backend and model (see below).

These are designed to surface your *own* patterns. There's no telemetry; the queries run against your local database and never leave the machine.

### Usage by model

The **Usage by model** panel in Analytics reads the per-turn usage records below and the transcripts of Claude sessions, and shows one bar per harness and model, scaled by total tokens (input, output, cache and subagent). Each row lists its cost, token total and turn count. Use the range switch to look at the last 24 hours, 7 days or 30 days.

- **Estimated costs** are prefixed with "est." when any part of a row's cost was estimated from public list prices rather than reported by the provider. Hover the cost to see the explanation.
- **Unpriced turns:** a row whose turns have no known cost (local backends, models Owlroom has no price for) shows "—" instead of a dollar figure. When only some of a row's turns are unpriced, the cost covers the priced turns and a note shows how many turns are unpriced.
- **Unknown models:** turns that recorded no model are grouped under "unknown".
- **Live updates:** the panel refreshes shortly after each turn finishes (at most once every two seconds), in addition to the dashboard's 30-second refresh.
- Only turns recorded since per-turn usage records were introduced appear. Older turns are not backfilled.

### Per-turn usage records

Each completed assistant turn also records which backend, harness, model and effort did the work, with its token counts, cost and duration. The dollar figure is labelled by where it came from:

- **Reported:** the agent reported the cost itself. Claude turns from versions that ran Claude in the chat view are of this kind.
- **Estimated:** Codex and Antigravity turns report no cost. When Owlroom knows the model's public list price (OpenAI and Anthropic models, including Claude models served through Antigravity), it estimates one from the turn's tokens and marks it as estimated.
- **None:** models Owlroom has no price for (such as Antigravity's Gemini models), turns that ended without reporting token usage, and local backends such as Ollama record no cost rather than a guess.

Turns you send from the composer and the follow-up turn Owlroom sends when a background task finishes are recorded. Turns in a Claude session are not: their tokens come from Claude Code's transcript, as described at the top of this page. Turns that produce no assistant text, and turns stopped before they finish, record nothing.

## Deleted-workspace summaries

Archiving a workspace doesn't drop its activity from the metrics. Closed-out work still counts toward leaderboards and 7-day deltas, so the dashboard keeps an honest picture of recent throughput even after cleanup.

## What gets queried over the network

| Source | Data | Trigger |
|---|---|---|
| Anthropic usage API | Subscription, tier, limit utilization | Opening the Usage panel or the Dashboard's Usage section; cached 5 min |
| Codex CLI (`account/rateLimits/read`) | Codex plan quotas and credits | Opening the Usage panel (at most every 5 min) or **Refresh**; selecting a Codex model |
| Antigravity CLI (`agy -p /usage`) | Antigravity quota windows | Opening the Usage panel or **Refresh**; an Antigravity session's composer meter; cached 5 min |
| OpenRouter credits API | Total, used, and remaining credits for OpenRouter-backed sessions | Composer meter refresh; 5-min cadence while active |
| Local SQLite | Everything else | On view; never network |

See [Privacy](../privacy.md) for the full network-activity ledger.

## See also

- [Authentication](authentication.md) — context on Pro/Max vs API-key billing
- [Privacy](../privacy.md) — data flow and local-only guarantees
