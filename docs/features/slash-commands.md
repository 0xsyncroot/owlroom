# Slash commands

> [!NOTE]
> This page is about agents other than Claude. In a [Claude session](claude-sessions.md#commands-and-names), `/` lists Claude Code's own commands and your skills, see [In a Claude session](#in-a-claude-session). Owlroom's own commands, such as `/loop`, `/schedule` and `/factory`, are not there; use the [Scheduled view](agent-scheduling.md#scheduled-view) or the [`owlroom` CLI](cli-client.md) instead.

Type `/` in the message box to open the slash-command picker. Owlroom aggregates commands from four sources, deduplicates them, and ranks the picker by recency so what you used last is one keystroke away.

## Built-in commands

Native commands ship with the app and always work. They split into two flavors:

**Local actions and settings shortcuts** — these don't contact the agent; they mutate the UI or open a settings panel.

| Command | Effect |
|---|---|
| `/clear` | Clear the chat history (UI-only). |
| `/add-dir` `[<path>\|list\|remove <path>\|clear]` | Add or manage extra directories in the active session's context (also works as `@add-dir`). With no arguments, opens a folder picker on local workspaces or lists attached directories. Applied across harnesses (`--add-dir` on Claude Code and Antigravity, `writableRoots` + developer context on Codex, and system context on generic ACP). |
| `/compact` | Compact the conversation. Works on every harness. On Claude Code the CLI handles it natively; on Codex Native Owlroom issues the `thread/compact/start` JSON-RPC. The timeline renders a compaction divider when the compaction completes. A failed compaction surfaces a notice instead of a divider. |
| `/plan` | Toggle plan mode on for the next turn. |
| `/model` `[<model>]` | Show the active workspace model, or set it inline (`/model opus`, `/model claude-3-5-sonnet`, ...). |
| `/permissions` `[readonly\|standard\|full]` | Show the current permission mode, or set it inline (`/permissions full`). At `readonly` and `standard`, Claude agents can't use shell or file-edit tools the level excludes, even read-only commands like `ls` or tools your own Claude settings `allow`. In a [review workspace](project-view-issues-prs.md#review-workspaces) the mode is always `review` (read-only) and can't be changed. Alias: `/allowed-tools`. |
| `/status` | Show session/permission status. |
| `/help` | Show available commands. |
| `/init` | Generate a `CLAUDE.md` for the current repo. |
| `/factory` `[goal \| status]` | Open the **Set up factory** sheet on this chat's project, with the goal filled in and this chat as context for the lead. `/factory status` opens the board of the project's active factory instead; it does not clear a refusal, so an agent still cannot propose again after it. It never sends a prompt to the agent and never starts anything: you finish the sheet. It also lets an agent propose a factory again in this chat after you chose **Keep working here**. Needs a local project. See [Starting a factory](factories.md#starting-a-factory). |
| `/loop` `<interval> <prompt>` | Schedule a recurring cron routine on this chat session (e.g. `/loop 5m run the tests`). See [Agent scheduling → Scheduled view](agent-scheduling.md#scheduled-view). |
| `/schedule` `[<when>] [<prompt>]` | Schedule a one-shot wakeup on this chat session, or open the New scheduled task dialog if args are missing. |
| `/login` | Start sign-in for the active model provider. Claude models open the Claude Code browser/manual-code flow; Codex models run `codex login`. |
| `/config` `[section]` | Open Owlroom settings (optional section: `general`, `models`, `appearance`, `notifications`, `git`, `plugins`, `experimental`; `usage` opens the Usage panel). |
| `/usage` | Open the Usage panel (Claude, Codex, and Antigravity subscription limits). |
| `/extra-usage` | Open the Usage panel and the claude.ai usage page to manage extra usage. |
| `/release-notes` | Open the changelog on GitHub. |
| `/version` | Show app + protocol version. |

**Prompt expansions** — these seed pre-written prompts that flow through the agent:

| Command | Effect |
|---|---|
| `/review [focus]` | Seed a code review of the current branch against its base. |
| `/security-review [focus]` | Seed a security-focused review of the current branch. |
| `/pr-comments [PR# or guidance]` | Summarize PR comments for the current branch. |

**Claude Code Plugins**:

| Command | Effect |
|---|---|
| `/plugin [install\|enable\|disable\|uninstall\|update\|manage\|browse\|marketplace]` | Open or drive Claude Code Plugins. |
| `/marketplace [add\|remove\|update] <source>` | Manage Claude Code marketplaces. |

## Custom commands

Drop a markdown file into one of these directories and it appears as a slash command:

| Directory | Source | Scope |
|---|---|---|
| `<repo>/.claude/commands/` | `project` | Available only in this repository |
| `~/.claude/commands/` | `user` | Available everywhere |

The file's basename (without `.md`) becomes the command name. A file in a subfolder has the folder in its name: `commands/fe/page.md` is `/fe:page`. Frontmatter is optional:

```markdown
---
description: Generate JSDoc for the selected file
argument-hint: <file path>
---

You are a JSDoc author. Generate complete JSDoc for the file passed as an argument:

@$ARGUMENTS
```

The file's body is the seeded prompt. Use `$ARGUMENTS` to interpolate whatever the user typed after the command name.

## Skills

A "skill" is a slash command backed by a directory rather than a single file — it can include supporting markdown, examples, and a `SKILL.md` that defines the command. Skills are discovered the same way commands are:

| Directory | Source |
|---|---|
| `<plugin>/skills/` | Plugin-contributed |
| `~/.claude/skills/<skill-name>/SKILL.md` | User-contributed |
| `<repo>/.agents/skills/<skill-name>/SKILL.md` | `project` |
| `<repo>/.claude/skills/<skill-name>/SKILL.md` | `project` |

Project skills are listed in the picker, but loading one is up to the agent's harness: Claude Code reads `.claude/skills`, and an entry from `.agents/skills` only loads in harnesses that read that directory. A project skill never takes the name of an Owlroom built-in command (such as `/plan`, `/review` or `/config`) or one of its aliases; the built-in keeps that name. Rename the skill directory if you want it in the picker.

The skill's directory name is the command name; `SKILL.md` provides the seeded prompt and frontmatter. A command or skill with `user-invocable: false` in its frontmatter is for the agent only and is not listed.

When the agent pulls in a skill mid-turn, the chat transcript shows a **Loaded skill** marker with the skill's name (book icon) as its own entry — not bundled into the collapsible "N tool calls" group, the same way agent runs and thinking blocks stand on their own — so you can see which skills shaped a response at a glance.

A [factory recipe](factories.md#editing-a-recipe) can name a skill or command as a role's prompt. The recipe editor suggests the names discovered here, and a name the project does not have is refused before a run starts.

## Plugin-contributed commands

Enabled Claude Code plugins (managed via the **Plugins** settings panel) can ship their own commands and skills. They appear in the picker tagged with their plugin's name. See the Claude Code documentation for plugin authoring; Owlroom discovers them automatically once installed.

## In a Claude session

`/` lists what Claude Code itself would list in the folder where the session works, under the same names. Owlroom reads it again each time you start to type a command, so a skill you just added is there.

Besides the folders above, that means:

- `.claude/skills` and `.claude/commands` in the folders above it, up to the top of the repository. A git worktree without these folders uses those of the main checkout.
- The same two folders in each extra directory that the session was started with.
- Skills and plugins that Claude Code synced from claude.ai, for the account that is signed in. Such a skill is listed as `/anthropic-skills:<name>`.
- The skills that a plugin's marketplace adds to it.

`/mcp`, `/skills` and `/model` show [lists of the app](claude-sessions.md#mcp-servers-and-skills) instead of Claude Code's pages. With something behind them, such as `/model opus`, they go to Claude Code as you typed them.

Some commands only have a page in Claude Code's own terminal, such as `/config` or `/hooks`. Owlroom then says so and offers a terminal tab: see [Pages that only the terminal has](claude-sessions.md#pages-that-only-the-terminal-has).

A skill is listed by the `name` in its `SKILL.md` when that name has no spaces and nothing else uses it, otherwise by its directory name. Claude Code does not read `.agents/skills`, and it refuses skills that are `"off"` under `skillOverrides` in its settings, so neither is listed.

If the list misses something, you can still type its name and send it. For a session on another machine only Claude Code's own commands are listed here, because your skills are not on that machine. **Skills** in the **+** menu, or `/skills`, shows the ones of that machine.

## In a Codex session

When [Codex holds the session](switch-agents.md), `$` or `/` lists the skills that Codex has switched on. Pick one and Owlroom writes it as `$name`, which is how Codex runs a skill. Add what it should do, then press **Enter**. Codex's own commands are not in this list, and neither is anything for a session on another machine. The list stays empty until somebody has said whether Codex may [trust the folder](switch-agents.md).

## Resolution order

When the same command name is contributed by multiple sources, the highest-priority one wins:

1. **Built-ins** for `/login`, `/plugin`, `/marketplace`, and `/factory` — reserved; never shadowable. A project command, user command, skill or plugin command named `factory` is hidden by the built-in `/factory`; rename yours.
2. **Project commands** (`<repo>/.claude/commands/`) — your repo's customizations.
3. **Project skills**: `<repo>/.claude/skills/`, then `<repo>/.agents/skills/`, except names that belong to a built-in (see above).
4. **User skills** (`~/.claude/skills/`), then **user commands** (`~/.claude/commands/`).
5. **Plugin commands** and skills.
6. **Other built-ins** (`/review`, `/config`, ...) yield to a project command, or a user command or skill, of the same name, so you can override them. Project skills cannot override them.

The picker shows the source label in muted text, so you can spot conflicts at a glance.

## Recency ordering

The picker sorts by recency of last use, then alphabetical. Use **Tab** to autocomplete and **Enter** to dispatch.

## See also

- [Pinned prompts](pinned-prompts.md) — for prompts you reuse but don't want polluting the slash-command namespace
- [Per-repo settings](per-repo-settings.md) — `.claude/commands/` lives alongside other repo-scoped config
- [Factories](factories.md) — recipes brief workers and reviewers from skills and commands; in a reviewer's tab `/permissions` cannot raise the `review` level
