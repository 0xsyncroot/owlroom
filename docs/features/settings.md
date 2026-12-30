# Settings

Open settings with `⌘/Ctrl + ,` or from the sidebar. The nav lists ten pages, then your projects. **Back to app** is at the top of the nav. A muted count next to a page shows how many of its settings differ from their defaults.

Settings for agents other than Claude are together under [Other agents](#other-agents).

## Finding and resetting settings

- **Search all settings** looks across every setting, not just the open page. Matches are grouped by page (for example, "Other agents") and show the label, description, and current value. Click a result to open its page and highlight the row. Old page names still work as search terms (for example "Storage" or "New chat defaults").
- **Modified only** limits the page, or the search results, to settings that differ from their defaults, with a count.
- A setting that has been changed shows a **Modified** tag and a **Reset** button that restores the default. Reset uses the same code path as changing the control.
- The **All projects** / project scope switch appears only on pages that store settings per project (**Pinned prompts**, and each project's page).
- **Keyboard** keeps its own search for shortcuts.

The sections below follow the nav order.

## General

<a id="general-and-updates"></a>

| Setting | Description | Default |
|---------|-------------|---------|
| Language | UI language: English, Spanish, Brazilian Portuguese, Japanese, Simplified Chinese, German, or French. See [Internationalization](internationalization.md). | English |
| Folder for copies | Directory for sessions that have their own copy of the files | `~/.owlroom/workspaces` |
| System tray | Show Owlroom in the tray. Closing the window keeps it running there while Claude works, this machine is shared or you are connected to another one. When off, closing the window always ends Owlroom. | Enabled |

### Apps

Controls for a session's **Open in** menu (it opens the session's folder in an editor, file manager, terminal, or IDE). Owlroom auto-detects installed apps; these settings tune how they're surfaced.

| Setting | Description | Default |
|---------|-------------|---------|
| Default terminal | Terminal app used by **Open in terminal** from session menus. Choose **Auto** to use the first detected terminal, or pick a specific detected terminal app. | Auto |
| Open-in menu | Choose which detected apps appear directly in that menu, and reorder them. Apps moved out stay reachable under the menu's **More** flyout. Until you customize this, every detected app is shown; once customized, newly-installed apps are added under **More**. Use **Reset to default** to go back to showing everything. | Show all detected apps |

### Command line

| Setting | Description | Default |
|---------|-------------|---------|
| Install the `owlroom` command | Installs (or reinstalls / updates / uninstalls) the bundled `owlroom` command-line client to a directory on your `PATH`. When the installed copy is stale, the button offers an **Update**. If the target directory isn't on `PATH`, a hint shows how to add it. | Not installed |

See [CLI client](cli-client.md) for what the `owlroom` command can do.

### Help

| Setting | Description |
|---------|-------------|
| Version | Shows the installed Owlroom version with a **What's new** link to the changelog. |
| Keyboard shortcuts | Opens the keyboard shortcuts reference modal. |
| Documentation | Opens the README of the Owlroom repository in your browser. |
| Report an issue | Opens a new issue in the Owlroom repository on GitHub. |

## Claude

Settings for the Claude Code sessions you open. Model, effort, thinking and plan mode are Claude's own; change them in the session, for example with `/model`.

| Setting | Description | Default |
|---------|-------------|---------|
| Sign in with | **Claude Code sign-in** or **API key**, for new Claude sessions. The line below says what is in use. Projects with their own Claude account, key or gateway don't change. See [Authentication](authentication.md#use-an-api-key). | Claude Code sign-in |
| Claude Code | Checks local Claude Code sign-in state with the official CLI. The refresh button performs an authenticated CLI validation request; sign-in runs `claude auth login`, streams progress back into Owlroom, and accepts the pasted browser code when Claude Code asks for one. Sign-in problems in a session or the Usage panel lead here. | — |
| API key | The key and the optional base URL for Claude sessions. **Change key** saves another one, **Remove key** deletes it from this machine. Shown when you choose **API key** or have saved one. | None |
| Claude accounts | Add, sign in, rename and remove extra Claude accounts. Each project then chooses which ones its sessions may use in **Claude accounts** in the project's settings. The others use **Sign in with**. See [Multiple Claude accounts](claude-accounts.md). | None (system login only) |
| Open sessions as | **Chat** or **Terminal**: how a session looks when you open it, for sessions with a terminal. Only sessions on a machine with an older Owlroom have one. You can switch in each session. All others open as a chat. | Chat |
| Open Claude with | **Permissions bypassed** starts Claude with `--dangerously-skip-permissions`, so it runs commands without asking. **My CLI settings** uses the mode from your own Claude settings. Applies to the next session you open. See [Permissions](claude-sessions.md#permissions-are-bypassed-by-default). | Permissions bypassed |
| Let idle sessions rest | **Never**, **15**, **30** or **60 min**: after how long a session that nobody uses gives its memory back. It goes on where it was when it is needed, and one that may lose something keeps running. See [Idle sessions rest](claude-sessions.md#idle-sessions-rest). | 15 min |
| Send usage data to Anthropic | Whether Claude Code reports how it is used and its own errors to Anthropic, which it also does with your own gateway. Off, a few commands of Claude Code are missing, like `/ultrareview`. Applies to the next session you open. See [Which data goes where](../privacy.md#which-data-goes-where). | On |

### Claude CLI flags

| Setting | Description | Default |
|---------|-------------|---------|
| Browse all flags | Find a `claude` CLI flag and click **Add** to pass it to every Claude session | None |
| Configured: checkbox and value | Turns an added flag on or off, and sets the argument passed to value-taking flags (e.g. `--permission-mode`) | — |

Flags are discovered at startup from `claude --help`. Owlroom's own reserved flags (model, session ID, etc.) are excluded from the list. Enabled flags are passed when a Claude session starts, so restart a running session to apply a change. Flags that only work in print mode, such as `--max-turns`, are left out.

Overrides for one project are set under **Claude CLI flags** in the project's settings and documented in [Per-repo settings → Claude CLI flag overrides](per-repo-settings.md#claude-cli-flag-overrides).

See [Agent configuration → Claude CLI flags](agent-configuration.md#claude-cli-flags) for details.

## Claude Code plugins

Install, turn on or off, configure, update and remove [Claude Code plugins](https://code.claude.com/docs/en/plugins), for all projects or for one. You can also add and remove plugin marketplaces. These are the same plugins the `claude` CLI uses, so they apply to Claude sessions too.

## Agents and providers

Which agent and model a new session starts with, and which agents you can start.

| Setting | Description | Default |
|---------|-------------|---------|
| Default agent and model | Agent and model for new sessions. For Claude it selects the agent; the version Claude runs comes from your CLI settings. Models: Opus 5.6, Sonnet 5.6, Haiku 5.5, Fable 5.2; older models such as Opus 5.5, Opus 5, Fable 5.1, Fable 5 / Fable 5 1M, Opus 4.8 / 4.7 / 4.6 / 4.5 and Sonnet 5.5 / 5 / 4.6 / 4.6 1M are under **More** in the picker. | Opus on Claude Code |
| Codex | One switch turns Codex on, with its models in the chat model picker. Its card then opens for signing in, testing and the model list. Independent from Agent providers. Turned on when the `codex` CLI is detected, unless you turned it off yourself. | On |
| Antigravity | One switch turns the Antigravity CLI (`agy acp`) on: its models in the chat model picker, the new session menu and the Usage panel. Independent from Agent providers. Turned on when the `agy` CLI is detected; turning it off by hand records an opt-out so detection leaves it off. | On (on upgrade, follows your previous Agent providers setting) |
| Agent providers | Show Ollama, OpenAI API, and custom providers here and in the chat model picker. Ollama is auto-enabled when its daemon is detected unless manually disabled. Codex and Antigravity have their own switches. | On (turned on once at first launch; Off and unavailable in builds without agent provider support) |
| Provider cards | Enable, test, sign in to, and refresh model lists for providers such as Codex, Antigravity, Ollama, and OpenAI API. | Provider-specific |
| Session naming model (Codex, Antigravity, custom agents) | The model used to name branches and sessions when that agent runs. Runs with the provider's own CLI. Claude sessions take the title [that Claude Code gives them](claude-sessions.md#the-session-names-itself) instead. | Auto (smallest available model) |
| OpenAI API: endpoint name | The card is headed **API endpoints**; each tab carries its endpoint's name: "OpenAI API" for `api.openai.com`, otherwise taken from the Base URL's host. Click the name on the selected tab to rename it; it is also the group heading in the chat model picker. | `OpenAI API`, or the endpoint host |
| OpenAI API: Protocol | Fixed to OpenAI Responses once the Base URL names `api.openai.com`. Otherwise **Auto-detect** checks whether the endpoint speaks Anthropic Messages (used directly by Claude Code) and otherwise uses OpenAI Responses through the gateway. Choose one to override. See [Protocol](providers/openai-codex.md#protocol). | Auto-detect |
| OpenAI API: Models | Checklist of every model the endpoint reports. Unchecked models are left out of the chat model picker. Includes a filter, **Selected only**, **Select all** and **Select none**. See [Choosing which models appear in the picker](providers/openai-codex.md#choosing-which-models-appear-in-the-picker). | All checked |
| OpenAI API: Add model ID | Adds a model id an OpenAI-compatible endpoint serves but does not report. Shown in the same list marked **Custom**, and kept across refreshes. | None |
| API endpoints: tabs and **+** | Every API endpoint is a tab in the one **API endpoints** card. **+** adds an endpoint from a Base URL and API key, tested on add. Each has its own key, protocol and models; added ones have a **Remove** button. See [Several endpoints](providers/openai-codex.md#several-endpoints). | One endpoint |
| Custom ACP agents | Add any local [Agent Client Protocol](https://agentclientprotocol.com) stdio CLI (presets for Gemini CLI, Goose, and OpenCode, or any custom command and arguments). Supports connectivity testing, ACP model discovery, manual fallback models, and removal. | None |

See [Agent configuration](agent-configuration.md) for detailed descriptions of each option.

## Other agents

For Codex, Antigravity and other agents. Claude sessions use Claude Code's own settings, so nothing on this page changes them.

### New chats

| Setting | Description | Default |
|---------|-------------|---------|
| Default effort level / Default Codex intelligence | How much the agent reasons. Codex and Antigravity use four levels (`low`, `medium`, `high`, `xhigh`). | Auto |
| Show thinking blocks / Show Codex reasoning | Display thinking blocks, Codex reasoning summaries, or Antigravity thought chunks in the chat UI. | Off |
| Default to plan mode | Start new sessions in plan mode. Codex sessions use Codex plan collaboration mode; Antigravity sessions use ACP `plan` mode. | Off |
| Default to fast mode (Codex) | Start new Codex sessions in fast mode. | Off |

### In the chat

| Setting | Description | Default |
|---------|-------------|---------|
| Group adjacent tool calls | Collapse adjacent regular tool calls into summary blocks that start collapsed (even while still running); the collapsed header lists which tools ran (e.g. `Read ×3 · Edit · Bash`). Click a chevron to expand. Each Agent call gets its own collapsible block whose status glyph, call count, token and duration usage stay visible while collapsed — before and after the turn ends — and two or more consecutive Agent calls roll up under one "N agents" header with per-state counts. When off, every top-level tool call, Agent call, and thinking block is shown inline and always expanded. | On |
| Show tool call input | Add expandable, copyable input details under tool call rows. | Off |
| Draw data blocks | Lets other agents show numbers, decisions, plans, screenshots and code as drawn blocks in chat. Off shows the raw JSON and stops prompting agents to use them. Claude is never asked to. See [Rich blocks](rich-blocks.md). | On |

### Tools for agents

<a id="documents"></a>

| Setting | Description | Default |
|---------|-------------|---------|
| Owlroom MCP | Let agents other than Claude interact with you through Owlroom's own UI: ask questions, request approval or feedback on a plan or decision, and present a conclusion of completed work, each shown as an interactive card in chat. Not used in Claude sessions. | Off |
| Attachments from agents | Lets agents put images, PDFs and files into the chat. | On |
| Let agents publish artifacts | Adds the artifact tools and a short note to agents other than Claude. Claude sessions do not get them. Turning it off removes both from new sessions, and running agents get a `documents_disabled` error from the tools; artifacts you already have stay as they are and stay searchable and restorable in the library. | On |

[Artifacts](documents.md) are self-contained HTML pages you can reopen, search and ask agents to revise. On Windows they need Microsoft Edge WebView2 152 or newer; with an older one the toggle is disabled and says so. Turning artifacts on applies to sessions you start afterwards. Turning them off also stops running agents from using the artifact tools.

### File checkpoints

| Setting | Description | Default |
|---------|-------------|---------|
| File checkpoints to keep | Not used for Claude sessions. Per-session cap on how many recent checkpoints retain their file-restore snapshot. Older checkpoints stay visible in chat history but the "restore files" affordance is dropped for them — the underlying `conversation_checkpoints` and `turn_tool_activities` rows are preserved, only `checkpoint_files` rows are pruned. Clamped to `[1, 1000]`. | 50 |

## Pinned prompts

Manage [pinned prompts](pinned-prompts.md): reusable prompt snippets for the chat box. The page has two panes. The left list shows prompts in composer order, grouped as the selected project's prompts, **All projects**, and **Under More**; each row shows a behavior icon, the name, a summary such as "Sends · new chat · gpt-5-codex", and its slot (**Pill 1** to **Pill 5**, or **More**). The right pane edits the selected prompt and saves automatically. Use the scope switch at the top of the page to list a single repository's prompts together with the global ones; per-repository prompts are also reachable from **Settings > Projects**.

| Setting | Description | Default |
|---------|-------------|---------|
| New prompt | Starts an unsaved draft. It is created once it has a name and a prompt. | — |
| Name | Label shown on the composer pill. Must be unique within its scope (all projects, or one project). | — |
| Available in | **All projects** or a single project. Chosen when creating a prompt; fixed afterwards. | All projects |
| Prompt | Text sent when the pill is clicked. Supports the **/** slash command picker. | — |
| When clicked | **Insert to edit** puts the text in the composer; **Send right away** sends it. | Insert to edit |
| Runs in | **This chat** (not offered in Claude sessions), or **A new chat**: a fresh session named after the prompt, instead of the one you clicked from. | This chat |
| Model | Model to select before the prompt runs. `Inherit` leaves the target session's model alone. | Inherit |
| Plan mode / Fast mode | Tri-state (`Inherit` / `On` / `Off`) overrides applied before the prompt runs. Plan mode is for agents other than Claude; fast mode is for Codex. | Inherit |
| Reorder | Drag a prompt, or use the up and down buttons. Order is kept within a scope and sets the pill order. | — |
| Duplicate | Creates a copy with " copy" added to the name. | — |
| Delete | Removes the prompt after a confirmation. | — |

## Git and worktrees

<a id="git-and-branches"></a>

| Setting | Description | Default |
|---------|-------------|---------|
| Branch name prefix | What the branches of sessions with their own copy of the files start with: **Git username**, **Custom** or **None**. **Custom** shows a field for the text. | Git username |
| Delete branch on archive | Delete the local branch when archiving a session that has its own copy of the files | Off |
| Archive on merge | Automatically archive a session when its pull request is merged. Only fires when the merge is attributable to that session — see [Auto-archive on merge](scm-providers.md#auto-archive-on-merge). | Off |
| Auto-fix CI failures | Start a new agent session when the CI of a session's branch transitions from passing/running to failed. The session prompt includes failed checks and, when supported by the SCM provider, failed log output. | Off |
| CI automation: Model | Picks the agent for auto-fix sessions. Claude then uses its own model; other agents use the model you pick. Leave unset to use the global default. | Use default model |
| CI automation: Prompt template | Prompt template for the created session. Supports `{{failed_checks}}`, `{{failure_logs}}`, `{{branch}}`, `{{pr_title}}`, `{{pr_url}}`, `{{pr_number}}`, and `{{all_checks}}`. | Built-in template |
| CI automation: Cooldown (seconds) | Minimum seconds between auto-fix session creations per session. Values are clamped to 60-3600. | 300 seconds |
| Show open issues in project view | List open issues from the resolved SCM provider on the project page. Pull requests are always shown. Requires a configured SCM provider (such as `scm-github`). See [Project page](project-view-issues-prs.md). | Off |

### Branch name prefix

- **Git username** — prefix with your git username (e.g., `sean/add-health-check`)
- **Custom** — use a custom prefix (e.g., `feature/`, `fix/`)
- **None** — no prefix, just the descriptive branch name

### Delete branch on archive

When enabled, archiving a session that has its own copy of the files deletes its local branch, including commits that aren't merged anywhere, and removes the session instead of keeping it as archived, so it can't be restored. The sidebar menu shows **Archive and delete branch** in red while this is on.

### Auto-fix CI failures

When enabled, Owlroom watches the SCM polling results for active sessions. A new auto-fix session is created only after an observed transition to failed CI, not for a failure that was already present when polling first saw the session.

The GitHub provider attempts to include failed log output in the prompt. Providers that do not implement log fetching still create the session with failed check names and links.

### Worktrees and storage

| Setting | Description | Default |
|---------|-------------|---------|
| Clean up all (N) | Opens the bulk cleanup modal for every archived session across every local project, grouped by project. Disabled when nothing is archived. | — |
| Rescan | Re-runs the orphan scan and refreshes every per-repo size. | — |
| Project card | One unified row per repository showing: icon + name, a **total** on-disk badge, and meta pills for `active X`, `archived Y · N archived`, and `orphaned Z · N orphaned` (only the pills that apply). | — |
| Breakdown chevron | Expands a repo card to list every session under it (with per-session size + active/archived status) **and** every orphaned worktree dir attributed to that repo (with size + path + per-row trash). | — |
| Clean up… (per row) | Permanently deletes selected archived sessions for that repo — worktree, branch, chat history. Lifetime metrics are preserved in `deleted_workspace_summaries`. Only rendered when the repo has at least one archived session. | — |
| Per-orphan trash icon | Inline destructive action on an expanded card. Opens a sticky confirm box at the bottom of the page, then permanently removes the orphan directory via `std::fs::remove_dir_all`. Refuses anything not strictly under the folder for copies or still used by a session. | — |
| Bulk orphan delete: Cancel | While a per-repo or "Delete all N orphans" purge is running, the Cancel button signals cooperative cancellation. The currently-running `remove_dir_all` finishes (the OS call can't be safely interrupted partway), then the loop stops and every remaining orphan is preserved. The confirm box stays open with a partial-progress summary so the user can re-run on what's left. | — |
| Unknown project card | Synthetic card at the top of the list grouping orphans whose parent-dir slug doesn't match any registered repository. Styled to call attention (red border, alert icon). Same per-orphan trash interaction as known-repo cards. | — |

The size readouts use binary units (KiB / MiB / GiB) and come from the `compute_storage_stats` Tauri command, which walks every session's worktree directory concurrently on the blocking pool. The orphan scan uses `scan_orphaned_worktrees`, which only looks at the configured `worktree_base_dir/<slug>/<wt_name>/` two-level layout — it does not scan arbitrary filesystem locations. Both run together on every time the page opens and on Rescan.

**Orphaned worktrees** typically appear when:
- A user deletes the app's database (`owlroom.db`) but the worktree directories survive on disk.
- Sessions were imported on another machine and the SQLite DB diverged.

The per-orphan delete action only removes the directory itself — it does not touch the parent git repository or its `.git/worktrees/` index, since orphan dirs are by definition no longer registered there. For worktrees still registered with a parent repo, use the per-row trash icon in the **Existing worktrees found** import dialog instead.

The cleanup modal shows live per-row progress while a run is in flight: a spinner next to pending rows, a green check as each row deletes, an X for failures, and a circled dash for rows the user cancelled. The Cancel button stays active during a run — clicking it (or closing the modal) signals cooperative cancellation, the in-flight row finishes, and every remaining row is skipped. Cancelled rows are untouched in the DB, so re-running cleanup picks them up.

Each row in the cleanup modal also shows the on-disk size of its worktree (binary units, sourced from the same `compute_storage_stats` scan the page uses), and the selection counter renders a running "X B to free" total so the user can see the disk impact before confirming. Rows whose archive is still in flight — i.e. `useWorkspaceLifecycle.archive` flipped the store entry to Archived but the backend hasn't yet committed the status flip — render disabled with a "still archiving" hint instead of letting the user click Delete and get a misleading "session no longer archived" failure. The modal re-runs the storage scan whenever the archived-id set in the store changes, so those rows become selectable as soon as the backend confirms.

The same modal is reachable from the project page's **Archived sessions** tab and from each per-repo settings page's **Session cleanup** field. See [Bulk cleanup of archived workspaces](git-worktrees.md#bulk-cleanup-of-archived-workspaces) for the full UI walkthrough and the matching CLI subcommand.

## Appearance and editor

### Appearance

| Setting | Description | Default |
|---------|-------------|---------|
| Follow system | Match the OS light/dark appearance automatically. When on, separate **Dark theme** and **Light theme** pickers replace the single theme picker. | Off |
| Color theme | Active color theme when not following the system (built-in or custom). | Default Dark |
| Dark theme / Light theme | Theme used for the dark and light appearances when **Follow system** is on. | — |
| UI font size | Interface font size (10–20px). Also adjustable with `⌘/Ctrl + =` / `-` and the View menu. | 13px |
| Terminal font size | Font size for terminals and Claude sessions (8–32px) | 13px |
| Show running commands in sidebar | Surface in-progress shell commands for each session in the sidebar. Also toggled from the sidebar's view menu under **Row display → Running commands**. | Off |
| Interface font | Sans-serif font for the UI. Pick a detected system font or **Custom…** to enter a font family name. | System default |
| Monospace font | Monospace font for code, diffs, and the editor. Pick a detected system font or **Custom…**. | System default |

When the theme is light or dark (including a custom theme's `color-scheme`), Owlroom also sets the native window theme to match, so window chrome, native dialogs and sandboxed artifacts follow the app theme rather than the OS. With **Follow system** on, the override is cleared and the OS setting applies.

See [Theming](theming.md) for details on built-in themes and creating custom themes.

### Editor

| Setting | Description | Default |
|---------|-------------|---------|
| Git gutter base | Which revision the editor's git gutter compares your buffer against. **Last commit (HEAD)** shows uncommitted changes only; **Start of the session's branch** shows every change made on this session's branch since it diverged from the repository's base branch (matches the [Changes panel](diff-viewer.md)). | Last commit (HEAD) |
| Show minimap | Displays Monaco's scaled-down file overview along the right edge of the editor. | Off |
| Show the open file in Files | Auto-expands ancestor folders, highlights the active editor file, and scrolls it into view in the Files tree. | On |

#### Git gutter base

The git gutter is the colored marker column to the left of line numbers in the file editor. By default it compares your editor buffer against `HEAD`, so the markers reflect uncommitted changes only.

If you'd rather see every change you've made in this session since branching from the repository's base branch, switch to **Start of the session's branch**. This matches the view in the **Changes** panel.

When the session is checked out on the base branch itself, that choice collapses to `HEAD`, so the gutter behaves identically. The setting is global — it applies to every session.

## Keyboard and notifications

### Notifications and sounds

| Setting | Description | Default |
|---------|-------------|---------|
| Sound source | Where notification sounds come from: **Owlroom and system sounds** (its own sound and your OS sound library) or **Sound packs (OpenPeon)** (downloadable packs). | Owlroom and system sounds |
| Active pack | When OpenPeon is selected, the sound pack used for event sounds. Manage packs via **Browse packs**. | — |
| Volume | Playback volume for notification sounds (0–100%). | 100% |
| Mute all sounds | Silence every notification sound without changing per-event selections. | Off |
| Event sounds | Per-event sound selectors for **Agent question**, **Plan ready**, **Work complete**, **Error**, and **New session**. Each row has a preview button. | Owlroom |
| Notification command | Custom shell command to run on notification. **Test command** runs it once. | — |

#### Notification sound

Each event in the table above has its own sound selector. Choose **Owlroom**, the sound that only this app has, or one of your system:

- **macOS**: System sounds from `/System/Library/Sounds/`
- **Windows**: the sounds in `C:\Windows\Media`
- **Linux**: only Owlroom's own

Select **None** for an event to disable its sound, or use **Mute all sounds** to silence everything.

#### Notification command

Run a custom shell command when a notification fires. The standard [environment variables](#environment-variables) are available, so your script can identify which session triggered the notification.

**Example** — send a Slack message:

```bash
curl -X POST "$SLACK_WEBHOOK_URL" \
  -d "{\"text\": \"Owlroom: $OWLROOM_WORKSPACE_NAME needs attention\"}"
```

### Keyboard

Use this list to review, rebind, or disable keyboard shortcuts. Disabled and rebound shortcuts are reflected in tooltips, command-palette labels, and the [Keyboard shortcuts](keyboard-shortcuts.md) reference.

| Setting | Description | Default |
|---------|-------------|---------|
| Navigation and Session | Sidebar, diff panel, terminal view, settings, fuzzy finder, command palette, tab, session, and project-jump shortcuts. | Platform defaults |
| Terminal | Terminal tab, pane split, pane focus, copy/paste, terminal panel focus, and terminal-only zoom shortcuts. `⌘/Ctrl + Shift + =` and `⌘/Ctrl + Shift + -` adjust only the terminal font size. | Platform defaults |
| Editor, Chat and Help | Shortcuts for the file editor, the chat of other agents and the shortcut reference. | Platform defaults |
| Voice | **Toggle voice input** and **Push to talk**. | `⌘⇧M` / `Ctrl+Shift+M`; Right `⌥` on macOS for hold-to-talk |

**Toggle plan mode** and **Send now, skipping the queue** work with agents other than Claude.

## Advanced

For special cases. Each part is closed until you open it.

### Environment

#### Environment variables

Owlroom sets the following `OWLROOM_*` environment variables in every subprocess it spawns — terminals, setup and archive scripts, the agent CLI, and notification commands.

| Variable | Description | Example |
|----------|-------------|---------|
| `OWLROOM_WORKSPACE_NAME` | Workspace name | `fix-auth-bug` |
| `OWLROOM_WORKSPACE_ID` | Workspace UUID | `a1b2c3d4-...` |
| `OWLROOM_WORKSPACE_PATH` | Absolute path of the folder the session works in | `/Users/me/code/myrepo` |
| `OWLROOM_ROOT_PATH` | Repository root path | `/Users/me/code/myrepo` |
| `OWLROOM_DEFAULT_BRANCH` | Default branch name | `main` |
| `OWLROOM_BRANCH_NAME` | Branch of the workspace | `sean/fix-auth-bug` |

The same six are also set with `CLAUDETTE_` instead of `OWLROOM_`, for scripts from before the app was called Owlroom.

Agent processes (Claude Code, Codex and Antigravity chats) also get two chat-scoped variables. Shell commands run by Claude Code and Antigravity (`agy acp`) inherit them, and Codex receives them as described below. When Antigravity's terminal sandbox is active, shell commands still inherit the variables, but the sandbox blocks access to Owlroom's data directory and IPC socket, so `owlroom agent run` degrades to running untracked unless the command runs unsandboxed.

| Variable | Description | Example |
|----------|-------------|---------|
| `OWLROOM_CHAT_SESSION_ID` | ID of the chat the agent belongs to | `5f0c9e2a-...` |
| `OWLROOM_CHILD_AUTH` | Credential that lets commands in this chat register runs with Owlroom. Valid only for this chat and only until Owlroom quits; never stored. | 64 hex characters |

For Codex chats, Owlroom passes the workspace variables and these two through Codex's `shell_environment_policy.set`, so they reach Codex shell commands even when your Codex config limits which variables it inherits. The workspace variables are set when the Codex app server starts. The two chat variables are set on each Codex thread instead, so the credential never appears on the app server's command line, where other users of the machine could read it. Your own `shell_environment_policy` settings still apply.

Agent sessions in the desktop app also get these:

| Variable | Description | Example |
|----------|-------------|---------|
| `OWLROOM_SESSION_ID` | The chat session the agent runs in | `9f8e7d6c-...` |
| `OWLROOM_FACTORY_ID` | The [factory](factories.md) the session's run belongs to. Set only for factory runs. | `5a4b3c2d-...` |
| `OWLROOM_FACTORY_RUN_ID` | The factory run | `1e2f3a4b-...` |
| `OWLROOM_FACTORY_ROLE` | The run's recipe role id | `implement-routine` |

They are fixed when the agent process starts. A fix round sent into a worker's running session keeps the original run's values, so identify the session with `OWLROOM_SESSION_ID`.

These are useful in [setup scripts](per-repo-settings.md#setup-script), [archive scripts](per-repo-settings.md#archive-script), [notification commands](#notification-command), and any tools you run in the [integrated terminal](integrated-terminal.md).

#### Shell environment

The **Shell environment** card shows env vars Owlroom captured from your interactive shell init (`.zshrc`, `.bashrc`, `.zprofile`, etc.). See [Shell environment](shell-environment.md) for the full feature page.

| Setting | Description | Default |
|---------|-------------|---------|
| Reload | Re-probes `$SHELL` immediately, picking up any rc-file changes. | — |
| Show / Hide (per row) | Toggle reveal of a captured variable's value. Values are masked by default. | Masked |
| Also block | Newline-separated glob list. Names matching any pattern are not forwarded to subprocesses. | empty |
| Turn off shell environment | Stops forwarding any captured shell vars. Per-project env-providers (direnv, mise, etc.) continue to work. | Off |

### Plugins and voice

| Setting | Description | Default |
|---------|-------------|---------|
| Voice providers | Choose and prepare voice input providers. If a provider cannot load in the current build, the row shows its own error while the rest of the list stays usable. | Platform-dependent |
| Source control | Toggle bundled Lua SCM providers such as GitHub. | Enabled |
| Environment providers | Toggle bundled Lua environment activators such as direnv, mise, dotenv, and Nix devshell. | Enabled |
| Environment providers: Timeout (seconds), each one | Maximum seconds to wait for a single env-provider invocation (`direnv export`, `mise env`, `nix print-dev-env`, etc.). A cold Nix flake can take 60–120s. Range 5–600s. | 120 seconds |
| Reload bundled plugins | Reseed bundled plugin files from the app bundle, preserving user-modified plugin files. | — |

### Community plugins

From the Claudette community, not made by Owlroom. Browse, install and remove themes, plugins and language grammars from the community registry, and approve new permissions an update asks for. See [Community registry and trust](community-registry-trust.md).

### Factories

App-level recipe templates for [factories](factories.md): who does what, with which model and prompt. A factory's own recipe is edited from its header, see [Editing a recipe](factories.md#editing-a-recipe).

| Setting | Description | Default |
|---------|-------------|---------|
| Silence threshold (seconds) | How long a factory run can say nothing before it counts as silent and the factory nudges it. Saved when you leave the field. A value under 30 or over 86400 (one day) is refused with the reason shown, and the saved value stays. | 600 |
| Factory subagent notifications | Play sounds, show OS notifications, mark worker sessions unread, and update tray attention for individual factory workers and reviewers. When off, only the lead and factory milestones notify you. | Off |
| Recipe templates | The saved recipes, in order. The first one is the recipe a new factory starts from in a project whose `.owlroom.json` has no `factory.recipe`, and it is marked **default**. Templates are also saved from a factory's recipe editor. | None (the built-in recipe) |
| New template | Opens the recipe editor on the built-in recipe. Give the template a name and **Save template**; saving under an existing name replaces it. A recipe with problems cannot be saved. | — |
| Edit | Opens a template in the editor. Saving under a different name adds a template and keeps the original. | — |
| Delete | Removes a template after a confirming second click. | — |

### Artifact CDNs

| Setting | Description | Default |
|---------|-------------|---------|
| Allowed CDNs | Hosts an artifact's scripts, styles, fonts and images may load from. Add a bare lowercase host name such as `cdn.example.com` (no `https://`, port or path); an invalid host is refused with a message and nothing is saved. Remove a chip to stop allowing that host. Reset restores the three defaults. | `cdn.jsdelivr.net`, `cdnjs.cloudflare.com`, `unpkg.com` |

A change applies the next time an artifact is opened.

### Tray icon

| Setting | Description | Default |
|---------|-------------|---------|
| Tray icon style | Tray icon rendering: `Auto`, `Light`, `Dark`, or `Color`. Disabled when the system tray is off. | Auto |

### Owlroom terminal

| Setting | Description | Default |
|---------|-------------|---------|
| Show the Owlroom terminal | Show a read-only terminal tab with the setup output of a session: environment providers and the setup script. The tab appears in the session when a setup script starts. Hiding it stops nothing. | On |

### Diagnostics

| Setting | Description | Default |
|---------|-------------|---------|
| Log level | File-log filter applied when `RUST_LOG` is unset. Bare levels are scoped to Owlroom's crates so dependencies stay below debug/trace, with `mdns_sd` capped at `warn`. Restart required for changes to take effect. | `default` (`info,owlroom=debug,owlroom_tauri=debug,owlroom_server=debug,mdns_sd=warn`) |
| Interface log level | How much of the React side's `console.*` output is mirrored into the daily log. Live — no restart needed. | Errors only |
| Log folder | **Reveal in file manager** opens `~/.owlroom/logs/`. **Copy path** copies its path. | — |

When `RUST_LOG` is set in the process's environment, the **Log level** select is disabled — the env var always wins. Uncaught browser errors and unhandled promise rejections are forwarded regardless of the **Interface log level** setting; the verbosity only gates the explicit `console.*` calls.

See [Diagnostics and logging](diagnostics.md) for the full pipeline (where logs go, JSON output, per-domain `RUST_LOG` filtering, multi-instance behavior, bug-report workflow).

## Projects

Per-repository settings (setup and archive scripts, branch overrides, Claude CLI flag overrides, pinned prompts, and more) are documented in [Per-repo settings](per-repo-settings.md). Each registered repository has its own entry in the nav, under **Projects**.

| Setting | Description | Default |
|---------|-------------|---------|
| Review prompt | The prompt a [pull request review](per-repo-settings.md#pull-request-reviews) starts with. | The repository's `.owlroom.json` prompt, else the built-in one |
| Model (pull request reviews) | The model reviews run on. ACP agents aren't listed. | The repository's `.owlroom.json` model, else the app default |
| Permissions (pull request reviews) | Always **Review (read-only)**, with fixed rules you can read but not change. See [what a reviewer can do, and the exceptions](project-view-issues-prs.md#what-a-reviewer-can-and-cant-do). | Review (read-only) |
| Branch naming instructions | For agents other than Claude, at the bottom of the page: how to name a branch after the first message. | None |
