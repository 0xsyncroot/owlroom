# Owlroom

Cross-platform desktop orchestrator for parallel Claude Code agents: Rust (Tauri 2) backend, React/TypeScript webview, SQLite, git worktrees, PTYs, a Lua plugin runtime, a local CLI over IPC, and a WSS remote server. Ships to macOS, Linux, and Windows; users upgrade in place with their existing data.

## Name

The app, its crates, commands, settings, folders and variables are called **Owlroom** (`owlroom`). It was called Coclaude before, and it used Claudette's name inside. Do not bring those names back.

What earlier copies left has to keep working: data folders, databases, `.claudette.json`, variables in people's scripts, pairing links, saved chats. `src/old_names.rs` recognises the old names for Rust; the UI does it where it reads saved text (`docRefBlock.ts`, `docToolCall.ts`, `filePathLinks.ts`, `draftStorage.ts`). Old folders are used where they are and never moved, because worktrees and Claude's session history hold full paths into them. The names also stay in the credits (`THIRD_PARTY_NOTICES.md`), in released migrations, and for the community registry `utensils/claudette-community`, which belongs to the original project. The GitHub repository was called `co-claude`; GitHub redirects the old address.

## About these instruction files

`AGENTS.md` files are the source of truth for agent instructions. This root file holds what applies everywhere; nested files hold what applies to one area and load when you work there:

- `src/ui/AGENTS.md` — frontend (React, Zustand, styling, vitest)
- `src-tauri/AGENTS.md` — Tauri binary crate (commands, notifications, voice, sidecars)
- `src/migrations/AGENTS.md` — schema migrations
- `src/plugin_runtime/AGENTS.md` — Lua plugin system
- `scripts/AGENTS.md` — dev launcher and platform tooling

Each has a sibling `CLAUDE.md` containing only `@AGENTS.md`, so Claude Code loads the same text. Edit the `AGENTS.md` files, never the `CLAUDE.md` stubs. Keep this root file under 32 KiB (Codex's default `project_doc_max_bytes`); move area-specific detail into a nested file instead.

The repository has no `.claude/skills/` yet: no shipped skills. If you add a skill, put it in `.claude/skills/<name>/SKILL.md` and keep procedures there, not here.

## Commands

The `Makefile` is the entry point; `make` lists every target. In the Nix devshell commands run as-is; otherwise they run through `mise exec` when mise is installed. On Windows without `make`, run the commands the `Makefile` shows.

```bash
make setup                  # toolchain (mise) + Rust and frontend deps
make dev                    # run the app via scripts/dev.sh (ARGS=--new|--clone|--clean); Windows: scripts\dev.ps1
make check                  # fmt-check + lint + typecheck + test
make fmt                    # cargo fmt + ESLint autofix
make lint                   # lint-rust (clippy, core crates, -D warnings) + lint-ui (CSS tokens, ESLint)
make typecheck              # bunx tsc -b; vitest does not type-check
make test                   # test-rust (core crates) + test-ui (vitest)
make test-rust T=<filter>   # e.g. T=migrations, or T='diff::tests::test_validate_file_path_rejects_traversal -- --exact'
make test-ui T=<path>       # one vitest file or pattern
make check-tauri            # clippy + tests for owlroom-tauri, not part of make check
make build                  # release build
```

Without `T`, the Rust tests run split over several processes (`scripts/test-split.sh`), which takes about a minute where one process takes five. One integration test file: `cargo test -p owlroom --test grants_enforcement`. The make targets pass `-D warnings` to clippy instead of setting `RUSTFLAGS`, so local builds keep their cache.

## Before you commit

Run what applies to what you touched:

- **Rust:** `make fmt lint-rust`, then `make test-rust T=<filter>` for what you changed.
- **`src-tauri/`:** also `make check-tauri`. `make check` leaves that crate out.
- **TypeScript or CSS:** `make typecheck lint-ui test-ui`. Run `make typecheck` after any TS change, tests included.
- **Everything except the Tauri and mobile crates:** `make check`.
- **User-visible change:** a docs update in the same PR (see Documentation discipline).
- **Lockfiles:** install with `bun install --frozen-lockfile`; don't change `bun.lock` unless you meant to.

## Never do

- Edit, rename, or delete a released migration (`src/migrations/AGENTS.md`).
- Spawn a subprocess with a raw `Command::new` (Windows specifics).
- Trigger a macOS permission prompt at app launch (macOS privacy-prompt contract).
- Fix a failing check by deleting tests, weakening assertions, broadening types, or removing UI controls, settings, or translation keys (Regression discipline).
- Put business logic in a `#[tauri::command]` wrapper (Architecture).
- Use npm, or raw color literals outside `theme.css` (`src/ui/AGENTS.md`).
- Read or write `PRAGMA user_version`.

## Architecture

Five crates in one Cargo workspace:

| Crate | Path | Role |
|---|---|---|
| `owlroom` | `src/` | Core library: models, db, git, diff, agents, transport. No UI or Tauri deps. |
| `owlroom-tauri` | `src-tauri/` | The app binary (`owlroom-app`). Thin `#[tauri::command]` wrappers over `owlroom`. |
| `owlroom-server` | `src-server/` | WSS remote server (TLS, pairing). Runs standalone or in-process for "Share this machine". |
| `owlroom-cli` | `src-cli/` | `owlroom` CLI; drives the running GUI over a local IPC socket. |
| `owlroom-mobile` | `src-mobile/` | iOS/Android remote-control client; pairs with a desktop or server. |

- **Logic lives in the `owlroom` crate.** Tauri commands parse input, call core, and map the result. Data types go in `src/model/`, stay IO-free, and derive `Serialize`.
- **Three entry points, one core.** Most operations are reachable from the GUI (Tauri command), the CLI (`src-tauri/src/ipc.rs`), and paired remote clients (`src-tauri/src/remote_host.rs`, `src-server/`). When you change one, check the others still do the same things around the core call (events, tray rebuilds, notifications). Move shared side effects into the core rather than copying them.
- **Shared ops:** `src/ops/` holds operations that more than one entry point calls (workspace lifecycle and sleep so far), shaped `(db, hooks, params) -> Result<_, OpsError>`. UI side effects go through the `OpsHooks` trait (the GUI's impl is `src-tauri/src/ops_hooks.rs`). Extend this pattern when an operation needs to reach another entry point, rather than duplicating it in a command, `ipc.rs`, and `src-server/`.
- **State:** UI state lives in Zustand slices. Agent sessions live in the Rust-side `AppState`. Streaming data (agent events, PTY output) flows as Tauri events. UI-only state (collapsed sections, panel widths, selection) is never persisted.
- **SQLite:** `rusqlite::Connection` is not `Send`. Call `Database::open(&state.db_path)` in each command and drop it there. It hands out a connection that an earlier command is done with (`src/db/kept.rs`), so it is cheap.
- **Where a session works:** `ops::project_folder::Place` decides. `Project` (the GUI, scheduled tasks, paired people) runs in the project's own folder and is marked by an empty `workspaces.branch_name`, `Workspace.in_project`. `OwnCopy` (CLI, factories, reviews, forks) gets a git worktree. That folder is the user's: never run a setup script, `git clean`, a branch delete or a removal there. Read its branch with `workspace_sync::branch_of`, which starts no git.
- **Agent backends** dispatch on `AgentBackendConfig::effective_harness` in `src/agent_backend.rs`, not on `AgentBackendKind`. `kind` only declares which harness is valid.
- **The CLI** is `src-cli/` (clap) talking to `src-tauri/src/ipc.rs`. It needs the GUI running. Prefer it over poking the SQLite DB directly. (`src-tauri/src/commands/cli.rs` only installs the bundled binary onto `PATH`.)
- **Shell environment:** `src/env.rs` captures the user's interactive shell env at launch. Every spawn site applies `crate::env::enriched_env().apply(&mut cmd)`; env-provider plugins (direnv, mise, dotenv, nix-devshell) layer on top. The captured env is full of secrets, so never log it whole.

## Regression discipline

Regressions are the main risk, ahead of style. Before changing behavior, identify the current contract and don't remove, rename, or silently reinterpret any of these unless the task explicitly asks for it:

- persisted DB fields
- Tauri command payloads
- CLI output
- plugin manifests
- settings keys
- localized strings
- terminal and session semantics
- worktree behavior
- visible UI workflows

Users upgrade in place, so new code must read data written by the previous release (`#[serde(default)]` / `#[serde(alias)]` on changed fields). The CLI, a paired server, and the mobile app may each be a version apart from the desktop.

An intentional behavior change is called out in the PR summary and pinned by tests. An incidental one is reverted to keep compatibility. Never fix a type, lint, or test failure by deleting tests, removing controls, dropping state fields, weakening assertions, or broadening types; fix the mismatch.

For a bug, confirm it first: read the code path, reproduce it, or check `git log` / `git blame` for why the code is that way. Then prove it with the narrowest test that fails before the fix. If a test is impractical, the PR carries a concrete UAT checklist.

## God files — keep diffs surgical

These files are already too large. Don't make them the default home for new behavior. Extract a focused module, hook, slice, or child component near the owning feature and wire it in. If the right home doesn't exist yet, create it in its own commit first.

- **Rust:**
  - `src/`: `agent/codex_app_server.rs`, `agent/antigravity_acp.rs`, `db/checkpoint.rs`, `diff.rs`, `git.rs`, `env.rs`, `plugin.rs`, `mcp.rs`, `mcp_supervisor.rs`
  - `src-tauri/src/`: `main.rs`, `ipc.rs`, `voice.rs`
  - `src-server/src/`: `handler.rs`
  - `src-tauri/src/commands/`: `chat/send.rs`, `scm.rs`, `workspace.rs`, `env.rs`, `agent_backends/mod.rs` and its largest siblings (`gateway_translate.rs`, `runtime_dispatch.rs`, `discovery.rs`, `config.rs`), plus any other command file already a few hundred lines long
- **Frontend** (`src/ui/src/`): `components/sidebar/Sidebar.tsx`, `components/chat/ChatPanel.tsx`, `components/chat/ChatInputArea.tsx`, `components/terminal/TerminalPanel.tsx`, `hooks/useAgentStream.ts`, and large CSS modules such as `Settings.module.css` and `ChatPanel.module.css`
- **Anything else** past roughly 1,500 lines of non-test code counts too, listed or not.

## Windows specifics

- **No raw `Command::new`.** A Windows GUI process has no console, so a child spawned without `CREATE_NO_WINDOW` flashes a blank `cmd.exe` window. It only shows in release builds, never in dev.
  - Build commands with the `owlroom::process` helpers, or call `.no_console_window()` (`CommandWindowExt`) before `.spawn()` / `.output()` / `.status()`.
  - Use `.new_console_window()` only for a terminal the user deliberately opens (cmd, pwsh, wt).
  - `clippy.toml` bans raw `Command::new` in the crates `make lint` covers, but does not fail the check in `owlroom-tauri`, so check spawn sites there by hand.
- Gate OS-specific code with `#[cfg(windows)]` / `#[cfg(not(windows))]` and friends. Don't assume Unix paths or shells.
- Only a release builds for Windows, so `cfg(windows)` code goes unchecked until someone builds it. Say in the PR how you verified it. For cross-compiling and Windows VMs, see `scripts/AGENTS.md`.

## macOS privacy-prompt contract

macOS attributes a permission (TCC) prompt to whatever triggered it, so an unprompted one at launch looks like spyware. Never touch CoreAudio, Speech.framework, or the microphone at app launch.

- **Voice status** uses the prompt-safe `PlatformSpeechEngine::availability()`. The prompting `prepare()` runs only inside `start_recording_locked`, when the user clicks the mic.
- **No prewarm:** there is no startup prewarm and no cpal device enumeration at launch.
- **mDNS exception:** mDNS discovery starts at launch on purpose, to keep the Nearby list populated. Changing that changes when the Local Network prompt appears, so it needs a deliberate replacement UX.

## Documentation discipline

Update the user-facing docs in the same PR as the feature change. That covers any user-visible change: settings, commands, CLI flags, keyboard shortcuts, environment variables, file locations, plugin manifests, and notification triggers. The docs site is `site/src/content/docs/` (Astro Starlight).

- **Feature pages:** `features/<topic>.mdx` covers one feature. A new feature gets a new page, registered in the sidebar in `site/astro.config.mjs`. A new setting on an existing feature updates its page.
- **Settings table:** `features/settings.mdx` has a row for every Settings panel control, under its `## <Section>` table.

If a change is intentionally undocumented (a debug-only flag, an internal env var), say so in the PR description.

## Testing patterns

- **Rust:** tests build throwaway git repos with `tempfile::tempdir()` instead of using fixtures or test databases. Async tests use `#[tokio::test]`. Test modules go at the bottom of the file in `#[cfg(test)] mod tests`.
- **TypeScript:** see `src/ui/AGENTS.md`.

## Commits and pull requests

- **Conventional commits:** types are listed in `CONTRIBUTING.md`; the header is at most 100 characters. Nothing checks this by itself.
- **Pick the type by who notices the change.** `feat`, `fix` and `perf` belong in the user-facing `CHANGELOG.md`, which is edited by hand. Contributor-facing work is `chore`, `refactor`, `test`, `ci`, or `docs`.
- **PR title:** use the conventional-commit form, because a squash merge turns it into the commit.
- **Opening a PR:** say what it closes (`Closes #N`), a summary, screenshots for UI changes, how to test it by hand, and which checks you ran.

## CI and releases

No check or build runs by itself on a push or an ordinary pull request. Run the checks under "Before you commit" yourself and put their results in the PR. If you could not run one, say why.

- **CI** (`.github/workflows/ci.yml`) starts when a pull request gets the label `ci`, or by hand. It runs `make check`, then `make check-tauri`. A later push does not start it again: take the label off and put it back.
- **Releases** (`.github/workflows/release.yml`) start only by hand on `main`, when a tag `vX.Y.Z` is pushed, or when a pull request with the label `release` is merged. For the last one, `release-on-merge.yml` looks up the label after each push to `main`, and CI has to pass before there is a draft. A tag must match the version in the `Cargo.toml` files, and `CHANGELOG.md` must have a section `## X.Y.Z`. The workflow builds Linux, Windows and macOS and makes a draft release that the owner publishes. The steps are in `CONTRIBUTING.md`.
- **Issues** (`.github/workflows/issue-agent.yml`): Claude or Codex analyses a new issue, or one with the label `claude` or `codex`. After the label `develop` it builds what the analysis says, as a draft pull request. A job that runs an agent has no token that writes, and a job that writes runs no agent and no code of the change. Keep it that way. `.github/scripts/issue-agent.sh` has the logic, `.github/agent/` the prompts.
- Never add one of these labels, start a workflow or push a tag unless the user asks for it.
- Start a workflow only from something that needs write access: a label, a tag or a click. Never from words in a title, a commit or a comment, because everybody can write those. Jobs on `pull_request` get no secrets and a token that only reads. Don't use `pull_request_target`.
- The workflows use the Rust version of `mise.toml`. Change it there and in `ci.yml`, `release.yml` and `issue-agent.yml`. Clippy of an older Rust finds less: use this version before you say that lint passes.

CI does not cover:

- `owlroom-mobile` (`make lint-mobile test-mobile`, macOS only)
- Windows, iOS and Android builds
- edits to a released migration
- the docs site (`cd site && bun install && bun run build`) and docs updates

The in-app updater is off (`UPDATES_ON` in `src-tauri/src/commands/updater.rs`). Do not promise updates inside the app in the docs or the UI. Builds are not signed.

## Working in parallel worktrees

- Each worktree has its own `target/`, `src/ui/node_modules`, and `src-tauri/binaries/`, all gitignored. A fresh one needs `cd src/ui && bun install`. Its first Cargo build is slow and CPU-heavy.
- `git stash` is shared across worktrees. Never use bare `git stash` or `git stash pop`; commit work in progress instead.
- Launch the app only via `make dev` (`./scripts/dev.sh`), which probes for free ports. Stop only processes you started, by PID, since other worktrees run processes with the same names.

## Dependencies

- Add dependencies conservatively. The binary must stay under 30 MB and cold start to interactive UI under 2 s. Prefer well-maintained crates with few transitive dependencies.
- Use `bun` for the frontend, never npm.
- A new dependency, font, picture or sound that ships needs a license that allows it. Add it to `THIRD_PARTY_NOTICES.md` when it is not MIT, Apache-2.0, BSD, ISC, Zlib, Unicode or public domain.

## Code style

- Rust edition 2024, default `rustfmt`, default `clippy` plus `clippy.toml`.
- TypeScript strict mode, with no `any`.
