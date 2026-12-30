# Multiple Claude accounts

Owlroom can run Claude Code as more than one account, for example a work subscription and a personal one. Each repository lists the accounts its workspaces may use and which one they use by default, and new Claude sessions start as that account.

If you never add an account, nothing changes: every workspace uses the account `claude` is signed in to on your machine, which Owlroom calls the **system login**. If you use an [API key saved in Owlroom](authentication.md#use-an-api-key), workspaces on the system login use that key instead.

## Add an account

1. Open **Settings › Claude**. Under **Claude Code** is a **Claude accounts** card.
2. Click **Add account**, name it (for example "Work") and click **Add**.
3. Click **Sign in** on the new row. Owlroom runs `claude auth login` for that account only; finish the browser flow, pasting the code back if Claude Code asks for one.

The row then shows the signed-in email. **Rename** changes the name, the refresh button re-checks the login with a real request, and **Remove** (click twice to confirm) signs the account out and deletes it.

## Choose accounts for a repository

In your project's settings (**Settings › Projects**), the **Claude accounts** section lists every account with a checkbox:

- Tick the accounts this repository's workspaces may use. An account that is not ticked is never used in this repository.
- **Default** picks the account a workspace uses until it chooses another. It can be the system login or any ticked account.

## Switch a workspace's account

> [!NOTE]
> The message box of a [Claude session](claude-sessions.md) does not have the menu for this. In this version, choose the account with the repository's **Default** above. A workspace that already has its own choice keeps it.

The menu offers:

- **Project default**, which follows the project's default (shown underneath) even if that changes later.
- **System login**.
- Each account ticked for the repository.

The choice applies to the whole workspace and takes effect the next time the Claude session starts. Use **Restart** in the session to apply it at once; the conversation continues.

If a workspace's account is later unticked for the repository or removed, the workspace falls back to the repository default; if the default account is removed, it falls back to the system login.

## How it works

Claude Code keeps its login with its config directory (`CLAUDE_CONFIG_DIR`). Owlroom gives each account its own directory under `~/.owlroom/claude-accounts/<id>/` and starts Claude with `CLAUDE_CONFIG_DIR` pointing there, so each account has its own login: a separate keychain entry on macOS, a separate `.credentials.json` on Linux and Windows.

So that conversations, settings and plugins stay the same whichever account runs, each account directory links these back to your normal Claude config directory (`~/.claude`, or `$CLAUDE_CONFIG_DIR` if you set one):

- folders: `projects`, `file-history`, `plugins`, `agents`, `commands`, `skills`, `output-styles`, `themes`, `todos`, `plans`, `teams`, `tasks`
- files, when they exist: `settings.json`, `settings.local.json`, `CLAUDE.md`, `keybindings.json`, `history.jsonl`

A folder missing from your config directory is created there first, so the link always resolves. Anything already present in an account directory is left alone.

Transcripts and Claude Code's checkpoints are shared, so a chat resumes under the new account after a switch. On Windows, folders are linked with a junction when a symbolic link isn't allowed; files need a symbolic link, which Windows allows only with Developer Mode on or as administrator, so otherwise each account keeps its own `settings.json` and `CLAUDE.md`.

What stays per account:

- **The login** (`.credentials.json` or the keychain entry).
- **`.claude.json`**, which holds the account's identity and the MCP servers added with `claude mcp add --scope user`. Add a user-scoped MCP server again for an account if you want it there, or configure it per repository instead.

While an account is in use, `ANTHROPIC_API_KEY` is not passed to Claude, whether it comes from your shell or an environment provider such as direnv, so the account's own login is what gets used.

## Limits and notes

- Accounts apply to Claude's own sign-in only. Codex, Antigravity and custom endpoints have their own sign-in.
- The **Usage** panel shows the system login's subscription usage, whichever account the workspace runs as.
- The model picker's subscription-only models follow the system login's sign-in method.
- Accounts are managed in the desktop app only; the `owlroom` CLI and paired remote clients have no account commands. Chats started from them still run as the workspace's account.
- Workspace and session names are generated with the workspace's account, like its chats.
