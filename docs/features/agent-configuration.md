# Agent configuration

You can set the model, effort and mode for each session, or set defaults for new ones.

> [!NOTE]
> **Which agents this page is about**
>
> Most of this page is about agents other than Claude, such as Codex. They have a message box and a header with these controls.
>
> A [Claude session](claude-sessions.md) runs the real `claude` CLI. It has no app header: use `/model`, `/effort`, `/fast`, `Shift+Tab` and the other commands inside Claude, and it reads your own Claude settings. Two parts of this page still apply to Claude: [Claude CLI flags](#claude-cli-flags) and the model names you use in [scheduled tasks](agent-scheduling.md) and the [`owlroom` CLI](cli-client.md).

## Model selection

In the chat view, select a model from the dropdown in the header. For Claude, these are the names you can give a scheduled task or a CLI command:

| Model | ID | Description |
|-------|-----|-------------|
| **Opus 5.6** | `opus` | Native 1M context window and effort levels through Max |
| **Sonnet 5.6** | `sonnet` | Native 1M context window and effort levels through Max |
| **Haiku 5.5** | `haiku` | Fastest, most affordable. Native 1M context window |
| **Fable 5.2** | `claude-fable-5-2` | Latest Fable; Anthropic's most capable widely released model. Native 1M context window (no extra usage), full effort support incl. XHigh, fast mode |

On the Anthropic API, Owlroom pins Claude Code's `opus`, `sonnet`, `haiku` and `fable` nicknames to the versions listed here by setting `ANTHROPIC_DEFAULT_OPUS_MODEL`, `ANTHROPIC_DEFAULT_SONNET_MODEL`, `ANTHROPIC_DEFAULT_HAIKU_MODEL` and `ANTHROPIC_DEFAULT_FABLE_MODEL`. It does this only when it starts Claude with a model that a task or command named; a session you open yourself is left alone. The version shown is then the version that runs, whichever Claude Code you have installed, and the same applies to subagents the agent starts with one of those nicknames. Claude Code older than v2.1.354 still runs Opus 5.6 and Sonnet 5.6 this way, but logs that it doesn't recognize them and turns off its advisor tool; update Claude Code to avoid that.

To use a different version, set the variable yourself, in your shell, a workspace env provider, or the `env` block of a Claude Code settings file, and Owlroom leaves it alone. Owlroom doesn't pin anything for alternative backends, or when `CLAUDE_CODE_USE_BEDROCK`, `CLAUDE_CODE_USE_VERTEX`, `CLAUDE_CODE_USE_FOUNDRY` or `ANTHROPIC_BASE_URL` is set in the environment or in a settings file's `env` block (managed, project or user). In those cases, and with server-managed or MDM-deployed settings it can't read, the nicknames resolve however your provider, organization settings and installed Claude Code decide, so the version can differ from the label. See [Claude Code model configuration](https://code.claude.com/docs/en/model-config#model-aliases).

Earlier-generation models (Opus 5.5, Opus 5, Fable 5.1, Fable 5, Fable 5 1M, Opus 4.8, Opus 4.8 1M, Opus 4.7, Opus 4.7 1M, Opus 4.6, Opus 4.6 1M, Opus 4.5, Sonnet 5.5, Sonnet 5, Sonnet 4.6, Sonnet 4.6 1M, Sonnet 4.5, Haiku 3.5) remain selectable in the picker as legacy entries.

The model belongs to the session, so you can use different models for different tasks.

Set the default model for new sessions in `Settings > Agents and providers > Default agent and model`.

### Switching models mid-conversation

You can change the model on an active chat at any time — from the toolbar dropdown or with the `/model` slash command. Whether the conversation continues depends on whether the swap stays inside the same runtime:

- **Same runtime (no context loss)** — Switching between models that resolve to the same harness keeps the full transcript. The very next turn streams from the new model with every prior message available. For example, two Codex models. Owlroom restarts the agent process with the new model and resumes the same conversation.
- **Different runtime (context migrated as a prelude)** — Switching to a model whose backend uses a different runtime — e.g., Antigravity to Codex — preserves the conversation by injecting the prior history into the new harness's very first turn. Owlroom reads every persisted message on the session, wraps it in a `<conversation-history>` block, and prepends that block to the user's next message before sending it to the new harness. The persisted chat history in the UI is unchanged; the prelude is only visible to the model on the next turn. Tool calls in the history are rendered as text — the new harness reads them for context but does not re-execute them. The first turn after a cross-runtime switch will be slower and use more input tokens than usual because the whole prior conversation is part of its input.

### When the model's context window is too small

If you switch to a model whose context window can't hold the current conversation, the agent's send fails with a "context length" / "input is too long" error. Owlroom detects that error class and inlines a **"Choose a larger-context model →"** link directly into the chat error banner. Clicking it opens the toolbar's model picker so you can pick a model with a larger window. The conversation is not lost — it stays in the chat panel, and your next send under the new model will resume it via the same in-place or cross-runtime path described above.

## Reasoning effort

Control how much reasoning the agent applies to each response. The table shows Claude's levels, which apply to scheduled tasks and CLI commands; Codex and Antigravity use Low, Medium, High and Extra High.

| Level | Description | Available Models |
|-------|-------------|-----------------|
| **Auto** | Let Claude decide (default) | All models |
| **Low** | Fast, minimal reasoning | Opus, Sonnet, Fable 5+ |
| **Medium** | Balanced | Opus, Sonnet, Fable 5+ |
| **High** | Deep reasoning | Opus, Sonnet, Fable 5+ |
| **XHigh** | Extended reasoning budget | Opus 4.7+, Fable 5+, Sonnet 5+ |
| **Max** | Maximum reasoning budget | Opus, Sonnet, Fable 5+ (effort-capable models) |

Select the effort level from the dropdown in the chat header, next to the model selector.

Set the default in `Settings > Other agents > Default effort level`.

## Extended thinking

When enabled, the agent shows its reasoning process in expandable "thinking" blocks before its response.

To show or hide these blocks for agents other than Claude, use **Show thinking blocks** in `Settings > Other agents`. In a Claude session, thinking is Claude Code's own setting.

## Advisor consultations

When Claude Code consults its advisor (a stronger reviewer model it can ask for guidance mid-turn), the chat transcript shows the consultation as its own entry, alongside thinking blocks and tool-call groups rather than inside them. The entry reads **Consulting advisor…** with a running glyph while the advisor works, then **Advisor consulted**. If the consultation fails, it reads **Advisor unavailable** with the error code the API returned (for example `max_uses_exceeded`).

Most advisor models return their advice encrypted, so only the model can read it and the entry shows only that the consultation happened. When an advisor returns plain-text advice, the entry gets an expand chevron that reveals it, like a thinking block. Consultations are saved with the turn, so they still show after a reload.

## Tool call details

Each tool-call row starts with a muted icon for the kind of call: reading a file, searching, editing, writing a new file, running a shell command, fetching from the web, or calling an MCP server. Rows inside an MCP server group skip the icon, since the group header already shows it. In a grouped block, a status glyph at the row's end says how the call went.

When `Settings > Other agents > Show tool call input` is enabled, tool-call rows in the chat timeline include an expand chevron for inspecting the exact input the agent sent to that tool. Code-like inputs such as SQL queries, JavaScript browser evaluations, shell commands, and JSON payloads render in a syntax-highlighted block; plain inputs such as file paths render as monospace text.

The expanded state sticks to each tool call while the chat panel re-renders, so you can keep a long query or command open while later tool activity streams in.

Sub-agent runs from the Agent tool render as their own expandable transcript blocks instead of being mixed into adjacent tool-call groups. Expanding one shows the delegated prompt, captured thinking blocks, nested tool calls, live progress, and the final result returned to the parent agent.

Each sub-agent row is titled with the task description the parent gave it. The second line shows a model chip, the sub-agent type when one was requested (e.g. `Explore`, `Plan`), and what it is doing now, as the tool and its target (`Read · src/agent/session.rs:214`, `Grep · "rounds" src/factory/`). Once it finishes, that line shows the first line of its result. On the right are a small sparkline of tool calls over time, the call count, tokens and elapsed time, and a pixel status glyph (running, done, failed or cancelled).

- **Model chip** — the model the sub-agent runs on. A solid chip means it was chosen, by the Agent call's `model` or by the `model` in the agent definition's frontmatter (project `.claude/agents`, your user agents, or a plugin's agents — including on paired remote workspaces). A dashed chip means it inherited the parent session's model. Hover the chip to see which. Codex workers show the model Codex reports; when a provider reports none, no chip is shown. The model is saved with the turn, so it still shows after a restart.
- **Silence** — if a running sub-agent goes more than 60 seconds with no event, its row reads **quiet 74s** in the warning colour (the **Overview** tab in the right panel shows live recency — "now", "4s ago", then **quiet 74s** — from the start).
- **Expanded row** — the model and why it was chosen, cumulative total tokens across the sub-agent's turns, the model's context window (shown only when known), the prompt, and the latest tool calls with how long ago each ran.
- **Stopping background agents** — each running background sub-agent row offers a **Stop** button (also available per item in the **Agents** pane), and parallel groups offer **Stop all** in the group header. Both work on local and paired remote workspaces.
- **Parallel agents** — when the agent launches several sub-agents back to back, they roll up under a single **N agents** header with up to 8 per-agent status glyphs (plus a `+N` overflow badge for larger fan-outs), live per-state counts (`2 running · 1 done`), the combined token total and elapsed time. Each sub-agent inside stays individually collapsible.
- **Long transcripts** — only the latest 8 nested tool calls are shown at first; **Show all N calls** reveals the rest. Long results are clamped behind **Show full result**. An active chat search matches titles, model names, sub-agent types, prompts, nested calls, and results, revealing matches so nothing is hidden.

Owlroom does not show a per-sub-agent cost: the CLI reports only a sub-agent's total tokens, not the input and output split a cost needs.
- **Background sub-agents** — a sub-agent started with `run_in_background` keeps updating after the turn that launched it ends: its nested calls, final result, and status land on the completed turn and are saved, so they survive a reload. If the session's CLI process exits while a sub-agent is still marked running, it is marked **stopped**.

## Data blocks in chat

An agent can show numbers, decisions, plans, screenshots and code as drawn blocks instead of prose: it writes a fenced code block tagged `metrics`, `chart`, `table`, `status`, `callout`, `choice`, `decision`, `plan`, `compare`, `annotate` or `code`, holding JSON, and the transcript draws it. Owlroom tells agents other than Claude about them. Claude sessions do not use data blocks. Every block, with an example of each, the limits, the **Choose** reply and the source line is on the [Rich blocks](rich-blocks.md) page.

To turn them off, switch off `Settings > Other agents > Draw data blocks`. The transcript then shows the blocks as raw JSON, and new agent sessions are no longer told about them or offered the `owlroom://rich-blocks` resource. A session that is already running keeps its system prompt until it restarts.

For a whole page the user will want to reopen, search and ask the agent to revise, agents publish an artifact instead. See [Artifacts](documents.md).

## Fast mode

Fast mode makes the agent answer faster. In the chat view it is available for Codex. In a Claude session, use `/fast`; see [fast mode](https://code.claude.com/docs/en/fast-mode) in the Claude Code documentation.

Toggle fast mode in the chat header toolbar. Set the default in `Settings > Other agents > Default to fast mode`.

## Plan mode

In plan mode, the agent runs read-only until it produces a plan you explicitly approve. See the dedicated [Plan mode](plan-mode.md) page for the full approval workflow, denial-with-feedback path, and CLI integration.

- **Toggle**: Click the plan mode button in the chat header, or press `Shift + Tab`
- **Default**: Set in `Settings > Other agents > Default to plan mode`
- **Slash command**: `/plan` enables plan mode for the next turn

In a Claude session, choose **+**, **Permission mode**, **Plan**, or press `Shift + Tab` in the terminal view. The plan then appears [as a card](claude-sessions.md#answer-claude) in the chat. Codex sessions use Codex's `collaborationMode: plan` workflow. Codex plan mode allows non-mutating repo inspection while planning; Owlroom shows the completed Codex plan in the normal approval card before sending the implementation turn.

## Chrome browser mode

Claude can use your Chrome browser for web tasks. In a Claude session, use `/chrome`, or add `--chrome` under [Claude CLI flags](#claude-cli-flags).

## Claude artifacts

A Claude session is the interactive CLI, so it can publish artifacts to claude.ai when your account allows it. Owlroom does not turn this on or off. To turn it off, set `CLAUDE_CODE_ARTIFACT=0` in your shell environment.

## Mid-turn steering

While an agent turn is running, you can queue follow-up messages. Type into the chat input and hit **Enter** or click **Queue** (the send button becomes **Stop** and **Queue** while the agent runs) — each message is added to the queue popover above the composer and delivered one at a time as later user turns. Use the queue row's edit action to revise a queued message before it is delivered; press **Enter** or the save button to save the edit.

Use the **Steer** action in the queue popover to send any queued item into the currently running turn instead of waiting for the queue to drain. Pressing **Cmd/Ctrl + Enter** steers the freshly typed composer text when the composer has text or attachments; when the composer is empty, the shortcut steers the top queued item. This is the lowest-friction way to course-correct without stopping the agent.

If you stop the running agent with **Escape** or the stop button, queued messages stay in the popover and stop auto-draining. You can send a fresh prompt from the composer, send one queued message manually, cancel individual queued messages, or clear the queue.

From the [CLI](cli-client.md):

```sh
owlroom chat steer <session-id> "Also update the integration tests"
```

## Claude CLI flags

The **Settings > Claude > Claude CLI flags** panel lets you choose which flags Owlroom passes when it starts a Claude session. A running session keeps the flags it started with until you restart it. Flags are discovered at startup by parsing `claude --help`; flags that Owlroom already controls internally (model, session ID, etc.) are filtered out so you can't set them twice. Flags that only work in print mode, such as `--output-format` or `--max-turns`, are never passed.

The same page has **Open Claude with**, which decides whether Claude starts with [permissions bypassed](claude-sessions.md#permissions-are-bypassed-by-default). A `--permission-mode` flag you add here wins over it.

### Global defaults

Find a flag under **Browse all flags** and click **Add**. It moves up to **Configured**, where its row shows:

- **A checkbox** that passes the flag to Claude sessions in every workspace.
- **A value field** (value-taking flags only) for the argument, e.g. a mode for `--permission-mode`.
- **Clear**, which removes the flag from the list.

Only enabled flags are appended to the `claude` invocation. Disabled flags are omitted entirely — Owlroom never synthesizes a `--no-*` form on your behalf. If you need to pass an explicit negation (e.g., `--no-foo`), enable that negation flag directly from the list if the Claude CLI exposes it as a distinct flag.

### Per-repo overrides

A project can override the global flags. Open its settings and find **Claude CLI flags**:

| Flag is under | Behavior |
|-------|----------|
| **Inherited from global** | Uses the global setting. Click **Override** to change it for this project |
| **Project overrides**, ticked | Passed in every workspace of this project, whatever the global setting is |
| **Project overrides**, not ticked | Not passed in this project, whatever the global setting is |

An override only takes effect when explicitly set — unset repo fields fall through to the global value. See [Per-repo settings](per-repo-settings.md#claude-cli-flag-overrides) for details.

## Agent providers

Owlroom can use other providers. [Codex](providers/openai-codex.md#codex) and [Antigravity](providers/antigravity.md) are their own agents other than Claude. [Ollama](providers/ollama.md) and the [OpenAI API](providers/openai-codex.md#openai-api) are models that the `claude` CLI uses, so they open as Claude sessions. These providers are configured in **Settings > Agents and providers**; Codex and Ollama are auto-detected and their model lists refreshed on startup when available, unless you manually turn them off.

The chat header shows only the controls the current agent supports.

→ Full setup, capability matrix, and per-provider instructions: **[Agent providers](providers.md)**

### Forward/backward compat: warning banner in models

If you run two builds against the same data folder, or go back to an older build, the newer build can write a backend entry whose `kind` an older build doesn't recognize yet. When that happens, **Settings → Agents and providers** shows an accent-tinted warning banner (the exact color depends on the active theme) naming the offending entry — your config isn't lost. The unknown entry is preserved as opaque JSON in your settings and reactivates automatically on a build that knows it. Saves from the older build splice the unknown entry back into the stored blob, so a downgrade-and-re-upgrade cycle is non-destructive.

## File references (@-mentions)

Type `@` in the message box to reference specific files in your workspace. A file picker appears showing matching files — select one to include it as context for the agent. Exact filename and path substrings rank first, and abbreviations or skipped-character queries can still match as ordered subsequences (for example, `cpanel` can find `ChatPanel.tsx`).

This is useful for directing the agent's attention to specific files:

> "Review the error handling in @src/api/handler.ts and suggest improvements"

When artifacts are on, the picker also lists artifacts whose title matches, after the files. Choosing one adds a pill that points the agent at that artifact. See [Artifacts](documents.md#ask-about-this-and--mentions).

## Default settings

**Default agent and model** in `Settings > Agents and providers` chooses what a new session starts with. The default is Opus on Claude Code.

For agents other than Claude, `Settings > Other agents` has these defaults for new sessions:

| Setting | Description | Default |
|---------|-------------|---------|
| Default effort level | Reasoning effort level | Auto |
| Show thinking blocks | Display thinking in the chat | Off |
| Default to plan mode | Start new sessions in plan mode | Off |
| Default to fast mode | Use fast mode (Codex) | Off |
