# File editor

Owlroom ships a full **Monaco** editor — the same code editor that powers VS Code — for opening and editing files in your workspace. It runs entirely offline alongside the agent chat, the diff viewer, and the integrated terminal.

## Opening a file

There are two main ways to open a file in the editor:

- **From the Changes panel** — click the **Open in editor** icon button (the file icon at the right edge of any changed-file row). Clicking the file path itself shows what [changed](diff-viewer.md) in it; the icon button is what lands you in Monaco.
- **From the Files tab** — switch to the Files sidebar to browse the workspace's file tree, and click any file to open it in the editor. Type in the filter box above the tree to narrow it to files whose name or path matches; their folders open while you filter, and clearing the box (or pressing `Escape`) restores the folders you had open. Added files are marked **A** in green and modified files **M** in amber.

A file opens beside the chat of a Claude session, so you can read it and go on writing.

- **Expand** gives the file the whole width. **Show session** puts the chat back beside it.
- **Hide files** closes the pane. Your files stay open as tabs.
- When you open more than one file, each gets its own tab with its own undo history.
- **Open in default app**, in the menu of a file or of its tab, opens it in the program that your computer has for such files: a web page in your browser, a document in Word. When the project is on another person's computer, it is **Open in browser**, and the file opens in yours.

In a session of another agent, a file opens as a tab next to the chat.

## Read Markdown and web pages

`.md`, `.svg` and `.html` files are shown as they look. The **eye** shows the file, and the code button beside it shows its source.

A web page runs with its own styles, scripts and pictures, as long as they are in the same project. It can't read your other files or anything of Owlroom. A link to a website asks you first. **Reload page** shows it anew.

The buttons above a file also save a copy of it and copy its contents.

## Files of another computer

In a shared session you can look through the folder of the project on the host's computer and open its files, also as Markdown or as a web page. See [Working together](working-together.md#look-at-the-files).

## Agent-managed files

Agents persist plans and memory notes outside your worktree — under `~/.claude/` (Claude Code) and `~/.codex/memories/` (Codex). When one of these paths appears in chat — in an `Editing` tool-call row, an agent message, or a plan card — clicking it opens the file directly in Monaco instead of failing the worktree path check.

Recognized locations:

| File | Location | Badge |
|------|----------|-------|
| Plans | `~/.claude/plans/**/*.md` | **Plan** |
| Project memory | `~/.claude/projects/<project>/memory/**/*.md` | **Memory** (or **Memory index** for `MEMORY.md`) |
| Other project notes | `~/.claude/projects/<project>/**/*.md` | **Project file** |
| Codex memory | `~/.codex/memories/**/*.md` | **Memory** (or **Memory index**) |

These tabs are **read-only** — they're for inspecting what the agent wrote, not editing it — and the pane toolbar shows a badge identifying the file kind alongside its full path. Everything else (only those allow-listed directories, never arbitrary absolute paths) still goes through the standard worktree security boundary.

## Read vs edit mode

Files open in read-only mode by default. Toggling into edit mode does **not** remount the editor — your cursor position, scroll offset, and undo stack are preserved as you switch in and out of edit mode.

Save with `⌘S` on macOS or `Ctrl+S` on Linux/Windows. The shortcut is scoped to the editor — it only fires when the editor has focus, so it won't collide with other panels.

## Editor menubar

Above the editor, Owlroom renders a compact **File / Edit / View / Go** menubar that surfaces the editor's most useful commands without needing to remember Monaco's keyboard shortcuts. The same items work whether the file is open in read-only or edit mode; items that don't apply (Save on a clean file, Format document on a binary) are disabled rather than hidden so the menus stay predictable.

| Menu | Items |
|------|-------|
| **File** | Save, Revert to saved, Reveal in Files panel, Close file |
| **Edit** | Undo, Redo, Find, Find and replace, Format document, Copy file contents, Copy path, Copy relative path |
| **View** | Turn on/off word wrap, Show/Hide minimap, Show/Hide line numbers, Zoom in, Zoom out, Reset zoom |
| **Go** | Go to file (`⌘/Ctrl + P`), Go to line, Go to symbol |

**Reveal in Files panel** opens the right-sidebar Files panel, expands the path's parent directories, and selects the file. **Copy path** copies the absolute on-disk path (joined with the workspace's worktree root), and **Copy relative path** copies the workspace-relative form.

The **View** toggles persist across windows and restarts — Word Wrap, Minimap, Line Numbers, and Zoom are stored as app settings (`editor_word_wrap`, `editor_minimap_enabled`, `editor_line_numbers`, `editor_font_zoom`) and hydrate on startup. **Zoom** is clamped to a 0.7×–2.0× range; **Reset zoom** returns the editor to 100%.

## Theme sync

Monaco's theme follows Owlroom's app theme automatically. Pick a theme in `Settings > Appearance and editor` and the editor restyles immediately, with no reload required. The same is true for dynamic colour changes — the editor observes the active theme and updates in real time.

See [Theming](theming.md) for the full list of bundled themes.

## Syntax highlighting & language services

Language detection is automatic — Monaco picks the language from the file extension, so opening `app.tsx` gives you TypeScript, `styles.css` gives you CSS, and so on.

Dedicated language services run for:

- **TypeScript / JavaScript** — full type-aware highlighting and diagnostics
- **JSON** — schema-aware validation and formatting
- **CSS / SCSS / LESS** — property and value validation
- **HTML / Handlebars / Razor** — tag and attribute completion

Each language service runs in its own web worker, so typing latency stays snappy on larger files. Everything is bundled with the app — no CDN fetches, no network required.

## Not the diff viewer

The Monaco editor is for **opening and editing files**. The [diff viewer](diff-viewer.md) is a separate component that uses Shiki for syntax highlighting and is optimised for reviewing hunks of changed code rather than free-form editing. Both stand beside the chat, each in a tab.

## Defaults

The editor ships with these defaults:

| Setting | Value | Toggle |
|---------|-------|--------|
| Font | Default mono stack (matches the rest of the app) | — |
| Font size | 13px (Zoom 1.0×) | **View → Zoom in / Zoom out / Reset zoom** |
| Line numbers | On | **View → Show/Hide line numbers** |
| Word wrap | On | **View → Turn on/off word wrap** |
| Minimap | Off | **View → Show/Hide minimap** (also in **Settings → Appearance and editor**) |
| Sticky scroll | Off | — |
| Whitespace rendering | On selection only | — |
