# Changelog

Owlroom is based on [Claudette](https://github.com/utensils/Claudette) 0.30.0. Changes before that are in [its changelog](https://github.com/utensils/Claudette/blob/main/CHANGELOG.md).

## Unreleased

## 0.0.1 - 2026-12-25

### New

- **Open a folder and work in it.** A project is a folder, like in an editor, with or without git. Sessions run Claude right there. Owlroom makes no copy and no branch, starts no git for it, and changes nothing in the folder. The right panel and the line under the message box show the folder and its branch.
- **Chat and terminal for the same Claude.** A Claude session opens as a chat. One click shows the same session in Claude Code's own terminal. Settings → Claude → "Open sessions as" chooses the first view.
- **Cards for Claude's questions.** Questions, plans and permissions appear as cards in the chat. You can also answer them in the terminal.
- **Write while Claude works.** Messages wait in Claude Code's own queue. "Send now" (Ctrl/Cmd + Enter) makes Claude read the message at once, and the stop button ends the current work.
- **Pictures and files.** Drop, paste or add them with "+" or Ctrl/Cmd + U. "+" also has folders, commands, connectors, plugins and the permission mode. "/" lists commands and skills, and "@" lists people and files.
- **"Trust this folder?"** Claude Code's first question about a new folder appears as a dialog.
- **Remote.** Turn it on for one session, all sessions on the same files, or a whole project. People on paired machines can then read, type and answer. Nobody sees a session before that.
- **Names and roles.** People choose a name and a role when they connect, for example "Mai - BA". A second person with the same name becomes "Mai 2". Only people see who wrote something; Claude gets the typed text.
- **Machines in the sidebar.** Each paired machine is a group that scrolls by itself. What is not shared with you is folded away.
- **Several people can send at once.** Their messages go in one after the other.
- **Human Team.** The right panel lists who is connected and which session each person is looking at.
- **Tag people with "@".** The person gets a notice and a purple dot, and everybody sees who a session waits for. Claude can tag people too.
- **History.** Each session lists who asked, answered, approved, stopped or shared what, and when. It stays on the host.
- **Lead sessions.** Give Claude a list of work. It opens other sessions and gives each one a part.
- **One dot for each session.** Grey works, blue finished, yellow needs you, purple waits for a tagged person, red is an error.
- **Overview in the right panel.** The session's folder and branch, people, tasks, background tasks and the files Claude changed.
- **Fork.** A message's menu opens a new, independent session with the conversation so far.
- **One app.** Closing the window while Claude works, or while this machine is shared, keeps Owlroom in the tray. Starting it again brings the window back.
- **Sleep idle sessions.** Frees the memory of all sessions that nobody uses now. You start it from the menu of a project or of the sidebar.

### Changed

- The app is called **Owlroom**. Until now it was Coclaude. The `claudette` command, your data folder and your settings keep their names. On Windows, uninstall a Coclaude that you built and installed before, because both would be installed next to each other. Leave "Delete the application data" off, so that your data stays.
- The app has a new icon, an owl whose eyes are a command prompt. The tray icon matches it. The same owl shows what your sessions do: only its face in small places, the whole owl in empty lists.
- **+** starts a session in the project's folder. Before, it made a git worktree with a branch of its own. Sessions you already have keep theirs. Factories, pull request reviews, forks from a turn and the CLI still make worktrees. For a copy of your own, ask Claude to work in a worktree, or import one you made.
- Owlroom starts git only when you ask for something of it, such as the tabs "Changes" and "Files". The number of changes shows when "Changes" is open.
- Archiving or deleting a session in the project's folder only takes it off the list. The folder, its files and its branches stay.
- A project is called like its folder. A second one with the same name also shows the folder above it. "Create new" only makes an empty folder.
- Setup and archive scripts run only for sessions with their own copy of the files.
- Claude runs as the real `claude` CLI, with your own settings. `claude -p` is no longer used for Claude sessions.
- Sessions open with `--dangerously-skip-permissions` by default. Settings → Claude → "Open Claude with" switches to your CLI settings.
- A new session shows the first words of its first message, then the title that Claude Code gives the conversation. A name you typed stays. The branch of a worktree is renamed after the title too, while nothing was pushed.
- The Dashboard is one page: counts, one list of all sessions with the waiting ones first, and usage. Usage counts the tokens, estimated cost, commits and results of Claude sessions.
- Settings are grouped into ten pages. Settings for agents other than Claude are together under "Other agents". The search still finds the old page names.
- The app opens maximized. The size and place you chose are kept for when you restore the window.
- The app does less work without a graphics card: long lists draw only what you see, moving signs change once a second, and a hidden window on Windows gives memory back.

### Removed

- The bundled GitLab plugin. Any git server keeps working for everything that is git; only pull request state needs a plugin (GitHub is included).
- The update check and the update channel. To update, install the new version over the old one.
- Settings that had no effect on the real CLI: extended thinking by default, Claude Code with Chrome, publishing Claude artifacts, team agents as session tabs, and a naming model for Claude. Use Claude Code's own settings and commands.
- The "Thinking" and "Claude in Chrome" choices of pinned prompts.
- The settings page "Experimental". Its settings are under "Other agents".

### Fixed

- "Import worktrees" and the cleanup of old worktrees no longer offer the repository itself, or a checkout that has a project or a session in it. When the project was a folder inside a repository, deleting that entry removed the whole repository.
- A message to a Claude that stands still after Enter is no longer called "not taken", which made people send it twice.
- Somebody who pairs just before Owlroom ends stays paired.
- People can join while many sessions start at once. That took up to a minute and could fail.
- What Claude writes appears in the chat, here and for everybody else, as it comes and no longer in jumps of a second or more.
- Sessions no longer clone Claude Code's official plugin list from GitHub when they start. Without a way to GitHub, thirty of them kept trying and took the whole computer. Set `CLAUDE_CODE_DISABLE_OFFICIAL_MARKETPLACE_AUTOINSTALL=0` to have it back.
- A message to a Claude that stands still for a while on a busy computer is delivered instead of refused.
- The window no longer stops for seconds when Windows is busy starting many sessions. Owlroom reads branches and remotes from git's files instead of starting git again and again.
- A message no longer stays in Claude's box without being sent when the machine is very busy.
- Opening a terminal on another machine no longer fails with "FOREIGN KEY constraint failed".
- Windows shows the notices of an app that was only copied, not installed. A click on one opens its session, also later in the notification center.
- `ANTHROPIC_BASE_URL`, auth tokens and custom headers reach Claude, so an internal gateway works.
- Keys typed quickly on a paired machine arrive in order.
- Terminal output goes only to the people in that terminal.
- Linux: stopping an agent also ends the processes it started when the computer's clock was set meanwhile.
