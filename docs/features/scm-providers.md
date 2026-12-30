# SCM providers

Owlroom shows pull request state and CI check results for every workspace, right in the sidebar. No in-app sign-in required — it wraps the CLI tools you already have authenticated (`gh`).

## What you see

**Sidebar PR tag** — when a session's branch has a pull request, a neutral tag at the right of its row shows its number (`#1062`) and a glyph whose shape carries the PR state:

- **Open** — pull-request glyph
- **Draft** — draft-PR glyph
- **Merged** — merge glyph
- **Closed** — closed-PR glyph
- **No PR** — no tag

The tag stays neutral; only a failing CI check on an open or draft PR turns it red. Hover the tag for the PR and CI state (for example "PR: open, CI: pending"). Dashboard cards show the same tag.

**PR status banner** — a color-coded banner appears above the right sidebar tabs showing the PR number (clickable), a status icon, and a human-readable label like "Ready to merge" or "CI failed."

**CI checks** — click the status in the banner to list the checks with their individual status. Click a check to open its page in your browser.

## How it works

Owlroom auto-detects your SCM provider by matching `git remote get-url origin` against known hostname patterns (e.g., `github.com`). A background polling loop fetches PR and CI data every 30 seconds across all active workspaces — no manual refresh needed.

All data is cached in memory, keyed by repository and branch. Concurrent CLI calls are capped at 4 to avoid overwhelming your machine.

## Requirements

| Provider | CLI tool | Auth |
|----------|----------|------|
| GitHub | [`gh`](https://cli.github.com/) | `gh auth login` |

Any other git server (Team Foundation Server, Azure DevOps, Gitea, a plain SSH server) works for everything that is git: sessions, branches, diffs, commits and pushes, with the sign-in your git already uses. Only pull request state and CI checks need a plugin.

If the CLI isn't installed or signed in, no pull request data shows. Check the provider under **Settings > Advanced > Plugins and voice**.

## Auto-archive on merge

Enable [**Settings > Git and worktrees > Archive on merge**](settings.md#git-and-worktrees) to automatically archive a workspace when its PR is detected as merged. The sidebar cleans itself up without manual intervention.

### How Owlroom decides the merge is yours

A workspace's PR is resolved by **branch name** — and merged PRs keep resolving for their branch forever, so the sidebar badge still renders after a merge. That creates a trap: a brand-new workspace whose branch happens to match an older, already-merged PR would otherwise be archived within a minute of its first prompt. Branch names collide more easily than you'd expect, because the first prompt of a workspace auto-renames its branch to a slug derived from that prompt — ask for something twice and you get the same slug twice.

Owlroom therefore archives only when at least one of these holds:

- **The PR merged at or after the workspace was created.** The merge plausibly came from this workspace's work.
- **Owlroom watched the transition.** This app session polled the *same PR number* and saw it go from open or draft to merged.

Either signal is enough, which keeps the feature working in both directions: providers that report no merge timestamp are covered by the observed transition, and merges that happened while the app was closed are covered by the timestamp. A merged PR inherited purely through a branch-name collision satisfies neither, so the workspace is left alone and a `declining auto-archive` line is written to the log.

This matters most when [**Settings > Git and worktrees > Delete branch on archive**](settings.md#git-and-branches) is also on, since that upgrades the archive into a hard delete of the workspace record, worktree, and local branch.

Custom SCM plugins should return `merged_at` (RFC 3339) on merged pull requests so the timestamp check applies. Plugins that omit it still work — they just fall back to the observed-transition check.

## Auto-fix on CI failure

Enable [**Settings > Git and worktrees > Auto-fix CI failures**](settings.md#git-and-branches) to automatically create a new agent session when a workspace's CI changes from passing or running to failed. Owlroom waits until checks have finished, applies the per-workspace cooldown, then opens a session with a prompt containing failed check names, links, branch and PR context, and failed log output when the provider supports it.

Workspaces of an active or paused [factory](factories.md) are skipped; the factory's lead handles their failures. [Review workspaces](project-view-issues-prs.md#review-workspaces) are skipped too, because they are read-only.

The bundled GitHub provider uses `gh run view --log-failed`. Custom SCM plugins can opt in by declaring and implementing the `ci_failure_logs` operation. If a provider does not support log fetching, the auto-fix session is still created with the check list and URLs.

## Custom plugins

SCM providers are **Lua plugins** that live in `~/.owlroom/plugins/<name>/`. Each plugin has a `plugin.json` manifest declaring which CLI it wraps, which hostnames it handles, and which operations it supports.

GitHub ships as a bundled plugin. It is written to disk on first launch and kept up to date automatically. If you've customized it, your changes are preserved. The GitLab plugin of earlier versions is no longer included: an unchanged copy is removed at the next start, one you changed stays and works like your own plugin.

### Optional pull request data

When Owlroom lists a project's pull requests, it calls `list_pull_requests` with a `scope` (`open`, `mine` or `review_requested`) and a `limit` of at most 50. Besides the basic fields, a plugin can return any of these for each pull request. Leave out what your provider doesn't report; an omitted field is treated as unknown.

| Field | Value |
|---|---|
| `labels` | List of `{ name, color }`, with `color` in hex without `#` (or an empty string) |
| `assignees` | List of logins |
| `requested_reviewers` | List of `{ login, name, kind }`, where `kind` is `user` or `team` |
| `latest_reviews` | One `{ login, state, submitted_at }` per person other than the author. `state` is their latest `APPROVED`, `CHANGES_REQUESTED` or `DISMISSED`, or `COMMENTED` if they gave no verdict |
| `review_decision` | `APPROVED`, `CHANGES_REQUESTED` or `REVIEW_REQUIRED` |
| `additions`, `deletions` | Number of changed lines |
| `updated_at` | RFC 3339 time |
| `head_sha`, `head_owner` | The head commit, and the owner of the repository it lives in |
| `is_fork` | `true` when the head is in another repository |
| `failing_checks` | Number of failing checks |

Plugins should also return `head_sha` (the full commit ID of the pull request's head) and `is_fork` from `get_pull_request`. [Review workspaces](project-view-issues-prs.md#review-workspaces) need both: without `is_fork` Owlroom treats the pull request as coming from a fork, and without `head_sha` it can't check what it fetched. GitHub also returns `head_owner`. `ci_status` receives a `number` argument when Owlroom knows the pull request number; use it in preference to `branch`. Plugins that ignore these keep working everywhere else.

An empty Lua table is not a valid empty list, so omit a list field instead of returning `{}`.

A plugin can also declare and implement `current_user`, returning `{ login }` for the signed-in user on the repository's own host, or `{}` when it can't tell. The bundled GitHub plugin does.

The plugin sandbox enforces strict security:

- **CLI allowlist** — plugins can only invoke the executables declared in their manifest
- **30-second timeout** — per CLI invocation
- **No filesystem or network access** — all I/O goes through the host API

## Environment provider plugins

The same Lua plugin runtime powers a second plugin kind: **env-provider**. Each env-provider activates when the workspace's worktree contains the file or signal it watches for, then prepares the environment for processes Owlroom spawns inside the worktree (terminals, agent subprocesses, [MCP servers](mcp-servers.md)).

Bundled env-providers:

| Plugin | Activates when | Required CLI |
|---|---|---|
| `env-direnv` | The worktree has an `.envrc` | [`direnv`](https://direnv.net/) |
| `env-mise` | The worktree has a `mise.toml`, `.mise.toml`, or `.tool-versions` | [`mise`](https://mise.jdx.dev/) |
| `env-dotenv` | The worktree has a `.env` file | None (parsed in-process) |
| `env-nix-devshell` | The worktree has a `flake.nix` with a default devshell | [`nix`](https://nixos.org/) |

Toggle individual providers in **Settings > Advanced > Plugins and voice**. Each plugin's manifest declares any user-configurable settings, including per-provider timeout caps for slow cold starts.

For direnv, Owlroom keeps the `direnv allow` safeguard content-aware. When you approve a blocked `.envrc`, Owlroom records that file's SHA-256 digest and can auto-allow future worktrees only when their `.envrc` content matches an approved digest. Editing `.envrc` changes the digest, so the next resolve prompts again before agents or terminals receive that environment.

For Nix devshells, terminals and agent harnesses do not consume direnv's shell/profile-derived environment. When `env-nix-devshell` detects a `flake.nix` or `shell.nix`, Owlroom enters the workspace through `nix develop` directly: terminals run plain `nix develop`, and agents run as `nix develop --command <agent> ...`. This keeps the Nix devshell independent from `env-direnv`, even in repos whose `.envrc` also says `use flake`.

A Nix shell can run commands of the project, and Nix doesn't ask. So Owlroom leaves it out until you trust the folder: when a project or a workspace opens or is created, and when a session starts, until you answered [its question](claude-sessions.md#before-claude-starts). A terminal that you open enters it right away, and so do the other things that you start there yourself: the **Environment** page in the settings of the project, its setup script when you run it again, its archive script, a sign-in to Codex, and **Trust** for direnv or mise.

If a bundled provider's required CLI isn't installed (e.g. `nix` missing on a non-Nix host), Owlroom marks it **not installed** in the Environment panel and silently skips it on every workspace spawn — no toast, no error. The toggle is locked in this state. CLI availability is probed once at startup, so if you install the underlying tool while Owlroom is running, restart the app to pick up the change.

When Owlroom **creates** a new workspace, the [repo setup script](per-repo-settings.md#setup-script) (if any) runs first with the system shell environment — deliberately, so a setup script can prime env-provider state itself (`direnv allow`, `mise trust && mise install`, generate a `.env` from a template, `nix flake check`) before any provider tries to read it. Owlroom then resolves the env-providers, and only after that does the workspace appear as ready. Selecting an **existing** workspace performs the same env warmup but skips the setup script (it already ran on create). In both cases, terminal tabs, agent subprocesses, and MCP servers wait for warmup before spawning. Non-Nix providers are applied as a merged environment; Nix devshell terminals and agents enter through `nix develop` directly.

The merged environment is cached per worktree and invalidated when watched files such as `.envrc`, `mise.toml`, `.env`, or `flake.lock` change. New terminals spawn with the refreshed env. Persistent agent subprocesses re-check the env before each turn and restart when provider output or provider evaluation metadata changes, so the next agent turn sees the updated shell environment. Already-running terminal shells keep their original process environment.

Drop your own env-provider into `~/.owlroom/plugins/<name>/` (one `plugin.json` + one `init.lua`) and Owlroom discovers it at startup.
