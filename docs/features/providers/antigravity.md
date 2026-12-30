# Antigravity

Owlroom supports Google Antigravity natively through the `agy` CLI's Agent Client Protocol (`agy acp`), speaking newline-delimited JSON-RPC 2.0 over stdio directly to the `agy` subprocess without going through the Claude Code CLI or a local HTTP gateway.

To go on with Antigravity in a session that you began with Claude, see [Claude, Codex and Antigravity in one session](../switch-agents.md). That needs only the `agy` command, not the settings on this page.

## Prerequisites

1. Install the Antigravity CLI (`agy`) following Google's [Antigravity Getting Started guide](https://antigravity.google/docs/getting-started).
2. Confirm `agy` is reachable on your `PATH` (or in `~/.local/bin/agy`, Homebrew, Nix, pnpm/bun/mise shims, or `%LOCALAPPDATA%\agy\bin\agy.exe` on Windows):

```sh
agy --version
```

3. Make sure **Settings > Agents and providers > Antigravity** is on. Antigravity has its own switch, like Codex, and does not need **Agent providers**.

On startup Owlroom checks whether `agy` is installed. When found, it turns on the **Antigravity** switch, enables the **Antigravity** provider, and populates its model catalog via `agy models`, unless you have turned Antigravity off by hand. Turning the switch (or the provider card) off records an opt-out, so the next launch leaves it off. Turn it back on to clear the opt-out.

If you upgraded from a version without the Antigravity switch, it starts in the same state as your **Agent providers** switch: on if Agent providers was on, off if you had turned Agent providers off (until `agy` is detected).

Turning the switch off moves any chat using Antigravity, and an Antigravity default model, back to Claude Code.

## Sign in

Antigravity uses the `agy` CLI's own Google OAuth credentials rather than an Owlroom-managed API key:

1. Open **Settings > Agents and providers**, find the **Antigravity** card, and click **Run agy login**.
2. Complete the Google OAuth flow in your browser.
3. Alternatively, select any Antigravity model in chat and run `/login`, or run `agy acp --login` directly in a terminal.

When sign-in finishes, Owlroom automatically tears down any stale `agy acp` subprocesses so your next turn picks up the refreshed credentials.

> **Using an API key instead of OAuth?** If `~/.gemini/antigravity-cli/settings.json` configures `modelProvider` for API-key authentication, Owlroom preserves `GEMINI_API_KEY` and `GOOGLE_API_KEY`. Otherwise (for standard Google OAuth accounts), Owlroom strips inherited `GEMINI_API_KEY` / `GOOGLE_API_KEY` variables from the `agy` subprocess so ambient keys in your shell do not hijack OAuth and trigger `401` errors.

## Configure

1. Open **Settings > Agents and providers** and locate the **Antigravity** backend card.
2. Click **Test** to verify ACP connectivity and authentication (runs a lightweight `session/list` check without creating a conversation).
3. Click **Refresh models** to pull the latest model catalog from `agy models`. Multi-level entries (for example `gemini-4-neon-low`, `gemini-4-neon-high`) are grouped into model families so you control reasoning depth from Owlroom's effort selector instead of duplicating rows.
4. Pick a default model if desired and keep **Enabled** toggled on.

## Runtime behavior

1. Owlroom spawns `agy acp` in the workspace worktree with `AGY_CLI_DISABLE_AUTO_UPDATE=true` so background CLI updaters never interrupt active turns.
2. Sessions use `session/new` for fresh conversations, `session/resume` (falling back to `session/load`) when continuing a saved chat session, and `session/fork` when forking a workspace from the latest checkpoint, preserving Owlroom's custom instructions across resumes.
3. **Live configuration switching:** changing the selected Antigravity model or reasoning effort calls ACP `session/set_config_option` directly on the running session without restarting `agy acp` or dropping conversation context. Reasoning depth maps Owlroom's effort levels (`Low`, `Medium`, `High`, `Extra High`) to Antigravity's ACP `thought_level` / `thinking_level` config option (`max` normalizes to `xhigh`; empty/`auto` normalizes to `high`). Toggle **Show thinking** in the chat toolbar to display or hide per-phase `agent_thought_chunk` reasoning blocks.
4. **Rich tool rendering & task progress:** Antigravity's native tools (`update_steps`, `invoke_subagent`, `run_workflow`, `edit_file`, `write_file`, `read_file`, `search_web`, `run_command`, and `mcp_<server>_<tool>`) are normalized into Owlroom's task tracker, subagent/workflow cards, edit summaries, file-read counts, and MCP server groups. Markdown artifacts written under `~/.gemini/antigravity-cli/brain/<conversation-id>/` open directly in Owlroom's file viewer when clicked in chat.
5. **Plan mode** sets Antigravity's ACP `mode` config option to `plan`, omits `--dangerously-skip-permissions`, syncs mode changes back to Owlroom's plan toggle, and presents a plan approval card when the agent finishes planning.
6. **Slash commands:** the `/` autocomplete menu merges live commands and skills advertised by `agy acp` (`available_commands_update`) alongside Owlroom's built-in commands.
7. **MCP servers** configured in Owlroom (including Owlroom's built-in scheduling and interaction bridge) are translated into ACP `mcpServers` entries (both `stdio` and `http` transports).
8. **Image attachments** are forwarded as ACP `image` content blocks when the server advertises image capability; text attachments are forwarded as text blocks.
9. **Tool approvals and interactive prompts** (`session/request_permission` and `elicitation/create`) surface in Owlroom's inline approval and question cards, including option-specific approvals (**Approve** / **Always allow**), security warnings, optional/skippable free-text fields, and combined choice + "Other" follow-up prompts. Interactive user prompts are never auto-approved.
10. **Permission levels** map to Antigravity ACP flags and mode:

| Owlroom permission | CLI flag | ACP mode |
|---|---|---|
| Read-only | *(none)* | `default` |
| Standard | *(none)* | `accept-edits` |
| Full access | `--dangerously-skip-permissions` (when not in Plan mode) | `auto` |

## Usage quota indicator

When an Antigravity model is selected, the composer's usage meter is always active. For `agy >= 1.1.11`, Owlroom queries `agy -p /usage --output-format json` (cached for 5 minutes) to display live Antigravity quota windows and reset times, falling back gracefully to Owlroom's local per-session token aggregate if quota polling is unavailable or signed out. The same quotas appear in the [Usage panel](../usage-and-metrics.md#usage-panel) whenever Antigravity is enabled.

## Troubleshooting

**Antigravity is not authenticated** — click **Sign in** in the in-chat auth callout, run `/login`, or click **Run agy login** in **Settings > Agents and providers**.

**`agy` CLI not found** — install Antigravity CLI and verify `agy --version` works in your login shell, then restart Owlroom or click **Test** in **Settings > Agents and providers**.

**Unexpected 401 errors with Google OAuth** — ensure no custom `modelProvider` entry in `~/.gemini/antigravity-cli/settings.json` points at an expired API key.

## See also

- [Agent providers overview](../providers.md) — capability matrix and architecture
- [OpenAI & Codex](openai-codex.md) — native Codex app-server and OpenAI API setup
- [Ollama](ollama.md) — local model setup
