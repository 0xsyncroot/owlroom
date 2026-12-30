# Code from forks

A pull request from a fork is code from someone you may not know. Checking it out is safe, but many tools run files they find in a folder: a setup script, `.envrc`, `mise.toml`, an agent's hooks. So a workspace that holds code from a fork starts **untrusted**, and nothing from its files runs until you allow it. A pull request whose origin Owlroom can't determine is treated the same way.

Pull requests from a branch of the same repository are not held back: their project settings and `.env` load as in any workspace, because their authors can already push to the repository. In a review, that [limits what read-only can guarantee](project-view-issues-prs.md#exceptions).

You can read the code, view diffs, chat with an agent about it, and open a terminal.

## What stays off

| Part | While untrusted |
|---|---|
| Scripts | The setup and archive scripts don't run, whether they come from `.owlroom.json` or from settings |
| Environment | No provider runs: direnv, mise, dotenv, nix devshell. The **Trust** button skips the workspace |
| Claude Code | Your own settings load; the project's `.claude/` and `.mcp.json` don't. All plugins you installed are off, because a plugin can start a language server that loads files from the project. Your extra CLI flags are left out |
| Codex | The project's `.codex/` doesn't load, including its config and rules, and plugins are off. Your own `~/.codex/rules` [still apply](#what-it-does-not-cover) |
| Other agents | Antigravity and custom ACP agents don't start, because they have no way to ignore a project's config. A Claude session can't [switch](switch-agents.md) to Codex or Antigravity either |
| MCP servers | Servers that run a command don't start. For Claude Code, servers reached by URL keep working |
| Git | Hooks, `core.fsmonitor`, and filter, diff and merge drivers are off. Git LFS, difftastic and delta keep working |

The git rules also apply to git commands that agents and terminals run in the workspace.

If Owlroom can't read the list of your Claude Code plugins, Claude Code doesn't start in the workspace.

Forking the workspace, or creating one from its branch, gives another untrusted workspace.

## Allow the code

A banner at the bottom of the workspace says the code comes from a fork and names the commit it is on. Read the changes, then choose **Allow for this workspace**. The environment loads at once, so direnv, mise and the other providers run right away. A running agent restarts on the same conversation with its next message, even while background tasks run.

If the workspace moved to another commit since the banner showed it, nothing is allowed. Read the new changes and choose again.

- The setup script does not run by itself afterwards. Run its commands in a terminal if you need them.
- Terminals that were already open keep the restricted git settings. Open a new one.
- Allowing covers this workspace only, including commits you or an agent pull into it later.
- When you review the pull request again and its author has pushed, the workspace becomes untrusted again. Owlroom stops its agents and closes its terminals before it checks out the new commit.

From the command line:

```sh
owlroom workspace allow-code <workspace-id>
```

The app asks you to confirm, and the command waits up to five minutes for your answer. So text in a pull request can't talk an agent into allowing the code: an agent can send the request, but only you can accept it. Inside an agent session or a terminal of the untrusted workspace the command is refused right away. A paired device allows directly, like the banner.

## What it does not cover

The gate stops code from running **by itself**. It does not sandbox commands:

- A command you type, or one you let an agent run, can start anything in the folder (`npm install`, `make`, a test suite). Check permission prompts with that in mind.
- **Open in terminal** and **Open in editor** start another app in the folder. Owlroom's settings don't reach it, so git hooks run there, and an editor may load the project's tasks and extensions. Editors have their own trust prompts.
- Your own Codex rules (`~/.codex/rules`) stay in force. A rule that allows `git push` lets Codex push without asking, also while it reviews a pull request.
- Your Claude settings stay in force too. If they allow an MCP tool, Claude uses it without asking, including in a review.
- Your own shell startup files and hooks load as usual. If your shell runs direnv or mise, their own trust prompts apply.
- Hooks and MCP servers in your user-level agent settings are yours. If one calls a script by a relative path, it finds the fork's copy.

## Environment variable

Processes started in an untrusted workspace have `OWLROOM_CODE_UNTRUSTED=1`, so your own hooks and scripts can check for it.
