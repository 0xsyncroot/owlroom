# Diff viewer

**Changes** shows what is different in the project's files, beside the chat. It reads everything from git and follows along while Claude works.

## Viewing changes

Open the **Changes** tab in the right column and click a file, or **Review diff**. All changed files stand below each other, and the list goes to the one you clicked. The chat stays in sight, and you can go on writing.

- **Added lines are green and removed lines are red.** In a line that was edited, the changed words are marked.
- **A new file has no colors**, because there is nothing to compare it with.
- **Unmodified lines** are left out. Click **… unmodified lines** to see those above a change, or **Show more lines** for those after the last one. This works for changes that reach up to the files on the disk.
- **The name of a file** folds and unfolds it. It stays at the top while its lines pass. Deleted files are folded at first, and very long changes wait for a click.

### Many files and very large ones

Only what is near the part you look at is loaded and drawn. The files below it follow while you scroll, so a project with thousands of changed files opens as fast as a small one.

- **More than 1,500 changed lines** in one file wait for a click.
- **A line of more than 2,000 characters** shows its beginning, and says how many characters follow. Such lines are common in minified scripts and generated JSON.
- **A change of more than 2 MB**, such as a new database dump, shows its beginning. Open the file to see the rest.

The buttons beside a file's name show a Markdown file as it looks, copy the file's contents, and open the file.

The bar at the top has:

- **Which changes you see**: everything since the base branch (`main → working tree`), only what is **Uncommitted**, or what is **Committed on this branch**. A commit you click in the right column shows its own changes.
- **Unified view** and **Split view**: old and new lines below each other, or beside each other.
- **Go to a file**: a list of the changed files.

**Expand** gives the changes the whole width, and **Show session** puts the chat back beside them. Changes share the place beside the chat with [open files](file-editor.md): each has a tab there.

In a session that somebody shares with you, the changes are those on their computer. When many people look at once, that computer reads them once for all.

## Changed files list

The **right sidebar** (`⌘/Ctrl + D` to toggle) displays a list of all files that have been changed in the current workspace. Click any file to go to its changes.

The top of the **Changes** tab sums the workspace's churn against the base branch (`vs main +120 −45`) and offers two actions:

- **Commit…** puts a commit request in the message box of the active session, so you can review it and send it to the agent.
- **Review diff** opens the changes beside the chat.

Each row shows the status letter (**A** added in green, **M** modified in amber, **D** deleted in red), the file name, its folder, and its added and removed line counts.

When the agent edits files, the chat timeline also shows a compact change summary: live edit tool calls include the file path plus added/removed line counts, and the completed turn ends with a collapsible per-file summary card. Click the "N files changed" header to expand the file list, then click any file row to see a lightweight inline diff preview. Open **Changes** for a full review.

## Change groups

The changed files list organizes files into collapsible sections, one per git layer. **Staged**, **Unstaged** and **Untracked** sit under **Uncommitted**; **Committed** and the branch's commit history sit under **Committed on this branch**:

- **Committed** — files changed on this branch compared to the base branch
- **Staged** — files added to the git index (`git add`)
- **Unstaged** — tracked files with working tree modifications
- **Untracked** — new files not yet tracked by git

Each section has a colored left border for quick visual scanning. A file can appear in more than one group — for example, a file with both staged and unstaged changes shows up in both sections. Clicking a file opens the changes of that layer, not the combined ones.

## How it works

Owlroom uses separate git operations per layer to build the changed-files list and to render the diff for a selected file. In some cases these are the same base command with different flags, and for untracked files the list and diff steps are different commands entirely:

| Layer | Changed-files list | Per-file diff |
|-------|--------------------|---------------|
| Committed | `git diff <merge-base>..HEAD --name-status` / `--numstat` | `git diff <merge-base>..HEAD -- <path>` |
| Staged | `git diff --cached --name-status` / `--numstat` | `git diff --cached -- <path>` |
| Unstaged | `git diff --name-status` / `--numstat` | `git diff -- <path>` |
| Untracked | `git ls-files --others --exclude-standard` | `git diff --no-index -- /dev/null <path>` |

The list updates automatically as the agent writes code, so you can watch changes appear in real time during streaming.
