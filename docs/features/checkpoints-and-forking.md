# Checkpoints and forking

> [!NOTE]
> Checkpoints are recorded for agents that chat inside the app, such as Codex, and stay available for earlier Claude conversations. [Claude sessions](claude-sessions.md) run in the CLI and do not record new ones; use [`/rewind`](claude-sessions.md#go-back-to-an-earlier-message) there. To go on from a Claude conversation in a second session, use [**Fork**](claude-sessions.md#fork) in a message's menu.

Long agent sessions accumulate decisions you might want to revisit. Owlroom captures **checkpoints** automatically as the agent works, lets you roll a session back to any of them, and lets you **fork** a workspace at a checkpoint when you want to keep the original alive while exploring an alternate path.

## What gets checkpointed

A conversation checkpoint is recorded at meaningful boundaries during a turn — when the agent finishes a tool group, when a plan is approved, and at the end of every completed turn. Each checkpoint captures:

- The conversation state at that point (which messages were sent, which tool activity completed).
- A snapshot of the worktree's files, scoped to what git tracks (or would track — `.gitignore` is respected).
- Files larger than 10 MB are skipped to keep the snapshot inexpensive.

Checkpoints are stored in Owlroom's database alongside the chat session. They don't pollute the git history of the workspace.

## Checkpoint storage

File bytes from snapshots are **content-addressed** — a unique blob lives once in the database keyed by its `sha256`, and every checkpoint that referenced those bytes points at the same row. A static asset that the agent never touched ends up stored exactly once across an entire workspace's history, regardless of how many checkpoints fire.

A per-workspace retention cap bounds how many recent checkpoints retain their file-restore snapshot. The cap defaults to **50** and is configurable under **Settings → Other agents → File checkpoints to keep** (range `[1, 1000]`). Older checkpoints stay visible in chat history and tool-activity timelines, but the "restore files" affordance is dropped for them — only the `checkpoint_files` reference rows are pruned, `conversation_checkpoints` and `turn_tool_activities` survive.

**Archiving reclaims file snapshots.** The retention cap only runs when a new checkpoint is written, and an archived workspace records no more checkpoints — so its snapshots would otherwise stay frozen in the database indefinitely. To keep the database bounded, archiving a workspace purges all of its `checkpoint_files` (and garbage-collects any blobs that lose their last reference), then runs a bounded incremental vacuum. That returns the freed pages to SQLite's reuse pool immediately, so the database stops growing — but the file on disk may not shrink right away (a fragmented freelist only fully compacts under a `VACUUM`; the one-time sweep below does that once, and a manual `VACUUM` reclaims it on demand). The conversation itself is untouched: `conversation_checkpoints` and `turn_tool_activities` survive, so chat history and tool timelines still render after a restore. Only the per-turn file-restore affordance is dropped for snapshot-only checkpoints (the norm) — the rollback UI simply hides the "restore files" option for them; legacy checkpoints that recorded a commit hash still fall back to a git-commit restore. Restoring the whole workspace still rebuilds its worktree from the preserved branch tip regardless. Deleting a workspace already reclaimed this data via the foreign-key cascade; this closes the same gap for the archive path.

The first time you launch a build with this behavior, a one-time background sweep (run after boot is acknowledged, alongside the legacy blob backfill) purges the `checkpoint_files` of workspaces that were **already** archived, then a single post-boot `VACUUM` returns the freed pages to the OS. This is what shrinks a database that grew large before archive-time reclamation shipped; it's gated by a completion marker so it runs only once.

For databases that grew before content-addressed storage shipped, a one-time background backfill runs after the app has acknowledged a healthy boot. It batches through legacy rows (no schema downtime — the read path falls back to the row's own `content` column for un-migrated rows), deduplicates them into the blob store, and marks completion in `app_settings.checkpoint_blob_backfill_done` so future boots can skip the scan when no legacy rows remain. After the backfill, Owlroom runs a post-boot SQLite `VACUUM` so the duplicate bytes reported in GitHub issue #940 are returned to the OS without doing that long-running rewrite during the updater's startup guard window. Progress is logged on the `owlroom::db` target.

## Rolling back

Each turn in the chat has a **Roll back to before this turn** button below it. It opens a dialog:

- **Roll back** — truncate the chat session to this point and discard later messages.
- **Also restore files to this checkpoint** — tick it to also restore the worktree's tracked files to the snapshot taken at that checkpoint. Only for a session with its own copy of the files: in the project's folder, Owlroom would overwrite what you or other sessions changed.

Rollbacks are scoped to a single chat session, so a rollback in one tab can't prune messages in another. If the agent is currently running a turn, rollback is blocked — stop the agent first.

The post-rollback state is the same as if the agent had finished at the chosen turn and you'd just opened the workspace fresh: the chat resumes from there, file state matches, and the next message you send continues the conversation naturally.

The agent's memory of the surviving turns is preserved across the rollback. Internally, Owlroom can't reuse the runtime's prior transcript (it still contains the discarded turns), so it mints a fresh session id and injects the remaining conversation as a synthetic prelude on the next user message. The mechanics mirror the cross-runtime model-switch path described in [Agent configuration → Switching models mid-conversation](agent-configuration.md#switching-models-mid-conversation). The first turn after a rollback is therefore slightly slower and uses more input tokens than usual, because the surviving conversation rides along as turn-1 input.

## Forking a workspace

Forking creates a **new** workspace that branches from a checkpoint without disturbing the original. Use it when you want to:

- Try a different approach without losing the current line of work.
- Hand off a partially-completed task while keeping the parent session as a reference.
- Experiment with a riskier plan and discard the fork if it doesn't pan out.

Click **Fork workspace at this turn** below a turn in the chat. Owlroom:

1. Picks a non-colliding name (`<source>-fork`, `<source>-fork-2`, ...) that doesn't clash with an existing workspace, branch, or worktree directory.
2. Branches the new worktree from the commit that the chosen checkpoint points to — so the file state matches the chosen turn.
3. Copies the chat messages and conversation checkpoints up to and including the chosen turn into the new session.
4. Copies the underlying Claude CLI session transcript when present, so the next turn can `--resume` without losing conversational context.
5. Copies the parent chat's toolbar selections — model, provider, fast mode, and reasoning effort tier — so the fork opens with the same picker state you had selected, rather than falling back to the global default.

The original workspace is untouched. The fork shows up in the sidebar as a new entry under the same repository. [Review workspaces](project-view-issues-prs.md#review-workspaces) can't be forked.

## Snapshots vs. checkpoints

Owlroom tracks two related concepts that are easy to conflate:

- **Conversation checkpoint** — a row tied to a chat session that lets you roll the session back. Created automatically.
- **Workspace snapshot** — a frozen capture of the worktree's tracked files used by the fork machinery (and exposed for diff comparisons). Snapshots are written to the database when a checkpoint is created, but you don't manage them directly.

When you fork, both are involved: the chat session is reconstructed from checkpoints, and the worktree branch is rebuilt from the underlying commit (with the snapshot used to verify file state).

## When forking can fail

The fork operation surfaces a few specific errors so the UI can react helpfully:

| Error | Meaning |
|---|---|
| Source workspace not found | Source workspace was deleted or archived. |
| Source repository not found | Repository was unregistered. |
| Source worktree missing | The worktree directory is gone — fork can't determine a base ref. |
| Checkpoint not found | The selected checkpoint was deleted (e.g. by a rollback in another tab). |
| Could not allocate fork name | Every `<source>-fork[-N]` candidate already exists. Rename existing forks or archive stale ones. |

## Auto-archive interaction

If you've enabled **Settings > Git and worktrees > Delete branch on archive**, archiving a fork deletes its branch, including any commits you made on it, and the fork can't be restored afterwards.

## See also

- [Git worktrees](git-worktrees.md) — how Owlroom structures the underlying branches and worktrees
- [Sessions side by side](parallel-agents.md) — running the original and the fork side by side
- [Plan mode](plan-mode.md) — combine plan-mode review with forking before approving a risky plan
