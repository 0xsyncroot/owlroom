# Sessions side by side

Owlroom can run several agents at the same time, in one project or in many.

## How it works

**+** next to a project starts a session with your default agent in the project's folder. For Claude that is the real `claude` CLI, as a [Claude session](claude-sessions.md). Owlroom makes no copy and no branch, and starts no git for it. It is like opening several terminals in the same folder.

So one agent can build a feature while another writes tests and a third answers questions, all in the same project.

### When sessions must not touch the same files

Sessions of one project see each other's changes at once. When two of them would change the same files, give one a copy of its own:

- Ask Claude to work in a worktree. Claude Code makes and removes it by itself.
- Or make one yourself with `git worktree add`, and [import it](git-worktrees.md#discovering-existing-worktrees) as a session.

[Factories](factories.md), pull request reviews, forks from a turn and [`owlroom batch`](cli-client.md) make such copies automatically, because their agents work on their own at the same time.

> [!NOTE]
> **The word workspace**
>
> These pages and the `owlroom` CLI call a session with everything open in it a **workspace**. In the app you see its session instead.

## Your first session

When nothing is open, the Dashboard suggests the project you used last and offers **Create session** and **Add project**. It also lists your other projects: click one to start a session in it. See [Your first session](../getting-started/first-workspace.md).

### The mascot

The Dashboard header shows the face of the Owlroom owl, and its eyes sum up your agents at a glance. With nothing running they are a command prompt, `>_`. While any agent runs, the cursor blinks. The eyes smile when sessions have finished with work for you to review, and open wide when an agent waits for an answer. An empty chat shows the whole owl at rest. With reduced motion turned on in your system settings, every pose holds still.

### Project page

Click any project header in the sidebar (or, with the sidebar grouped by **Project**, press `⌘/Ctrl + 1` – `⌘/Ctrl + 9` to jump to the Nth project) to open its [project page](project-view-issues-prs.md): active workspaces, open pull requests and archived workspaces. Selecting a workspace from there leaves the project page; the **Dashboard** button in the toolbar (top-left) returns to the global view.

With the sidebar grouped by **Project**, the shortcut counts only the projects the view menu's **Projects** filter shows. Grouped by **Agent**, **PR** or **None**, the same `⌘/Ctrl + 1` – `⌘/Ctrl + 9` shortcut jumps directly to the Nth **visible workspace** instead — counting top-to-bottom in the order the sidebar shows, after its sort, and skipping any rows inside a collapsed group. Hold `⌘/Ctrl` to see the position badges (1–9) overlaid on the rows they target.

### When all tabs are closed

If you close every tab inside a workspace (chat sessions, diff tabs, file tabs), the workspace switches to a similar card that lists recent sessions and has a **New session** button. Press `⌘/Ctrl + T` to open a new session — the workspace itself stays running, only its tabs were closed.

### The new chat menu

When a workspace shows tabs, for example for a file or a second agent, the `+` at their end opens a menu:

- **Open**: the terminal, a file (the command palette's file finder), or the workspace in your editor when one was detected.
- **New chat with**: every enabled agent backend the model picker offers, your default first with its model and the `⌘/Ctrl + T` hint. Picking another backend starts the chat on that backend's default model.
- **Start from a pinned prompt**: pinned prompts set to open their own chat.
- **Agent settings…**: opens **Settings → Agents and providers**.

Type to filter the menu. `Enter` runs the first match, so `+` then `Enter` still starts a plain chat with the default agent. Arrow keys move through the items and `Escape` closes the menu.

In the sidebar, a dot at the right end of a session's row says how it stands. Point at it to read it in words:

| Dot | Meaning |
|---|---|
| Red | It ended with an error. |
| Yellow | The agent needs a decision from you: a permission, a plan or a question. |
| Purple | You were tagged there. |
| Grey, blinking slowly | The agent works, or a helper that it started still does. |
| Grey ring | The agent is through, but a command that it started still runs, like a server. |
| Blue | The agent finished, and you haven't opened the session since. |

A session with nothing new has no dot. The open one has a dot while something runs in it or it needs you. When several apply, the first in the table shows. A folded project shows the most urgent dot of its sessions.

Each chat tab shows the session's status glyph, its name and, once known, the model it uses.

## Start more sessions

- **+** next to a project starts a session in a new copy of its code. The project's group opens in the sidebar, so you see the new one.
- `⌘/Ctrl + T`, or **New session on the same files** in a session's menu, starts another session in the same copy. It stands below the first one.
- **New session with** in the same menu, or in a project's menu, starts another agent or a [pinned prompt](pinned-prompts.md).

## Switch between sessions

- **Click** a session in the sidebar.
- **Search**: press `⌘/Ctrl + K` and type a name.
- **Jump**: `⌘/Ctrl + 1` – `⌘/Ctrl + 9` jumps straight to the Nth project (repository) when the sidebar is grouped by project, or to the Nth visible session under any other grouping
- **Cycle the tab strip**: `⌘/Ctrl + Shift + [` and `⌘/Ctrl + Shift + ]` move one slot left/right through the unified tab strip (workspace tabs, chat sessions, diffs, file tabs) — useful when you want to flip between *open tabs* rather than projects

## The sidebar's view menu

The filter button beside the sidebar's **Sessions** heading opens the view menu. It decides which sessions the sidebar shows and how it lays them out. Every choice is remembered across restarts.

- **Projects**: show every project (**All projects**, the default) or only the ones you tick. Pick several to watch a few projects at once; untick the last one, or tick every project, to go back to all.
- **Group by**: **Project** (the default) puts workspaces under their project. **PR** groups them by pull request state: merged, in review, draft, in progress, closed and archived. **Agent** groups them by what their agent is doing, needs you, running, to review, failed and idle, with archived workspaces last. **None** shows one flat list.
- **Sort by**: the order inside each group. **Manual** (the default) is the order you drag workspaces into; a project you've never reordered keeps the automatic order, which puts open pull requests first and merged or closed ones last. **Agent activity** puts the ones that need you first, then running, to review, failed and idle, most recent first within each. **Recent** puts the most recently active workspace first. **Name** sorts by name, with numbers in natural order.
- **Row display**: choose what each workspace row shows: its **Turn count**, **Running commands** (the same option as **Settings → Appearance and editor → Show running commands in sidebar**), its **PR tag**, and its **Branch**.
- **Filters**: **Show archived** brings archived workspaces back, **Hide sleeping** drops sleeping ones, and **Hide base branch** drops any workspace checked out on its project's base branch: the default branch Owlroom detected for the project, or the base branch set in its repository settings (a remote prefix such as `origin/` is ignored, so `origin/main` hides a workspace on `main`). If Owlroom doesn't know a project's base branch yet, nothing in it is hidden. When the filters leave the sidebar empty, it offers **Show base branch** to turn this off.

When any filter is on, or the project list is narrowed, the filter button shows how many. Drag workspaces to reorder them while the sidebar is grouped by project and sorted by **Manual**. Under any other sort, rows can't be dragged, so your saved manual order is never overwritten; switch back to **Manual** to reorder.

Use the arrow keys to move through the menu, `Right` or `Enter` to open a submenu, `Left` to close it, and `Escape` to close the submenu and then the menu.

## States of other agents

Agents other than Claude, such as Codex, have three states:

- **Running** — the agent is actively processing a prompt (shown with a status indicator in the sidebar)
- **Idle** — the agent is waiting for your next prompt
- **Stopped** — the session has ended; send a new message to restart it

Press **Escape** to stop a running agent at any time. For Claude sessions, see [what the status means](claude-sessions.md#what-the-status-means).

When an agent mentions a workspace file such as `README.md` or `src/main.rs` in the chat transcript, click it to open that file in Owlroom's editor tab. Absolute paths in inline code, such as `/tmp/report.csv`, can also be clicked; Owlroom opens them with your system's default app when they are outside the current workspace. Web links in the transcript still open in your default browser.

## Open in another app

Use the button at the top of a session to open its folder in a detected editor, file manager, terminal, or IDE. The primary button uses the detected app's native icon and opens the first preferred app; the chevron shows the app list and a copy-path action. JetBrains IDEs such as IntelliJ IDEA, PyCharm, PhpStorm, WebStorm, DataGrip, DataSpell, GoLand, CLion, Rider, RubyMine, RustRover, Aqua, Fleet, and Writerside are detected from the standard app install plus JetBrains Toolbox launcher scripts.

If you have a lot of apps installed, **Settings > General > Apps > Open-in menu** lets you choose which ones appear directly in the menu (and reorder them) — the rest fold into a **More** flyout at the bottom of the list. New apps detected later are added under **More** once you've customized the list; **Reset to default** restores the full list.

The sidebar workspace menu's **Open in terminal** action uses the detected terminal list too. Configure **Settings > General > Apps > Default terminal** to pin Ghostty, iTerm2, Alacritty, Warp, or another detected terminal; leave it on **Auto** to use the first detected terminal.

## A session's menu

Right-click a session in the sidebar for its actions: rename, sleep, archive, copy the path, open the folder in your file manager, and so on. **Delete…**, at the bottom of the menu in red, removes the session for good. **Archive** keeps its conversation, so you can restore the session later.

For a session in the project's folder, both only take it off the list. The folder, its files and its branches stay as they are.

A session with its own copy of the files is different. **Delete…** also deletes the copy and its branch, and first lists what would be lost, such as commits that aren't on the base branch and files with uncommitted changes. **Archive** removes the copy from disk and keeps the branch. If the copy still has uncommitted or untracked files, Owlroom keeps the directory so that work isn't lost, deletes only the files git ignores (build output such as `target/` or `node_modules`, and ignored files like `.env`), and reuses the directory when you restore the workspace.

## Sleeping workspaces

Put a workspace you aren't using right now to sleep to stop everything Owlroom runs for it in the background, without archiving it. Right-click its session in the sidebar and choose **Sleep**. Its name dims in the sidebar, and the [Dashboard](dashboard.md#not-running) lists it under **Not running**.

While a workspace sleeps:

- Its agent processes are stopped, including an agent that is mid-turn. The conversation is kept, and the next message resumes it.
- Its integrated terminals are closed. The terminal tabs stay, and fresh shells start when the workspace wakes.
- Owlroom stops polling its pull request and CI status, so CI auto-fix and archive-on-merge don't act on it.
- Owlroom stops checking its branch for external renames.
- Its scheduled tasks are held, not disabled. A task that came due while the workspace slept fires once when it wakes.

The worktree, branch, chat history, and terminal tabs are kept, and the workspace stays asleep across app restarts.

Every running Claude Code process keeps memory. To free it for everything you don't need right now, choose **Sleep idle sessions** in a project's menu, or in the menu of the session list for all projects. The number behind it says how many sessions that is, and the entry isn't there when there is none. Owlroom leaves a workspace awake when one of its sessions:

- works, or has a dot in the sidebar, because you haven't seen its news yet
- waits for a decision or for a person
- has text or files in the box that you haven't sent
- is open in somebody else's window, or is the one you have open
- is a lead, was opened by one, or is a [fork](claude-sessions.md#fork)
- left something running, such as a dev server or a command in a terminal

To wake a workspace, open it, or right-click it and choose **Wake**. A message sent to a sleeping workspace from the CLI also wakes it. Archiving a sleeping workspace clears its sleep state, so it comes back awake if you restore it.

To keep sleeping workspaces out of the sidebar, open the sidebar's view menu and turn on **Hide sleeping** under **Filters**. The setting is remembered across restarts. Each group then ends with a line such as "3 sleeping hidden"; click **Show sleeping** on it to bring them back.

Sleep is available for local workspaces only. Workspaces on a paired remote machine don't show the option.

## Setup and archive scripts

A project can run a script when a session gets its own copy of the files, and another when that is archived. They never run in the project's own folder. Use these for project-specific provisioning that the agent shouldn't have to do every time:

- **Setup script** — runs once after the worktree is created. Good for `bun install`, `pnpm install`, `cargo fetch`, `nix develop --build` — anything that primes the dev environment.
- **Archive script** — runs once before the worktree is removed. Good for cleanup of side-effect resources (Docker volumes, ngrok tunnels, etc.).

Configure them per repository with **Setup script** and **Archive script** in the project's settings. See [Per-repo settings](per-repo-settings.md) for the full schema.

While a setup script runs, the new session shows that it runs and for how long. When it finishes, you can open the full log. A run that fails or times out opens by itself and shows a message.

## Start many from the CLI

With the [`owlroom` CLI](cli-client.md) you can write a plan that creates several workspaces and sends a prompt to each.

```yaml
# plan.yaml
repository: my-repo
defaults:
  model: sonnet
workspaces:
  - name: builtins-tsx
    prompt_file: ./prompts/43-builtins.md
  - name: shell-rs
    prompt_file: ./prompts/44-shell.md
    model: opus
  - name: validator
    prompt: "Add input validation tests"
```

```sh
owlroom batch validate plan.yaml    # Lint without creating
owlroom batch run plan.yaml         # Create + dispatch
```

The CLI talks to the running desktop app, so the new workspaces appear in the sidebar and start their agents immediately. An agent can run the same commands. If you want Claude to split the work itself, use a [lead session](lead-sessions.md).
