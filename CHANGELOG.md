# Changelog

Coclaude is based on [Claudette](https://github.com/utensils/Claudette) 0.30.0. Changes before that are in [its changelog](https://github.com/utensils/Claudette/blob/main/CHANGELOG.md).

## Unreleased

### New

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
- **One app.** Closing the window while Claude works, or while this machine is shared, keeps Coclaude in the tray. Starting it again brings the window back.
- **Sleep idle sessions.** Frees the memory of all sessions that nobody uses now. You start it from the menu of a project or of the sidebar.

### Changed

- Claude runs as the real `claude` CLI, with your own settings. `claude -p` is no longer used for Claude sessions.
- Sessions open with `--dangerously-skip-permissions` by default. Settings → Claude → "Open Claude with" switches to your CLI settings.
- A new session shows the first words of its first message, then the title that Claude Code gives the conversation. A name you typed stays. A new branch is renamed after the title too, while nothing was pushed.
- The Dashboard is one page: counts, one list of all sessions with the waiting ones first, and usage. Usage counts the tokens, estimated cost, commits and results of Claude sessions.
- Settings are grouped into ten pages. Settings for agents other than Claude are together under "Other agents". The search still finds the old page names.
- The app opens maximized. The size and place you chose are kept for when you restore the window.
- The app does less work without a graphics card: long lists draw only what you see, moving signs change once a second, and a hidden window on Windows gives memory back.

### Removed

- The bundled GitLab plugin. Any git server keeps working for everything that is git; only pull request state needs a plugin (GitHub is included).
- The update check and the update channel. There are no releases to update from yet.
- Settings that had no effect on the real CLI: extended thinking by default, Claude Code with Chrome, publishing Claude artifacts, team agents as session tabs, and a naming model for Claude. Use Claude Code's own settings and commands.
- The "Thinking" and "Claude in Chrome" choices of pinned prompts.
- The settings page "Experimental". Its settings are under "Other agents".

### Fixed

- Opening a terminal on another machine no longer fails with "FOREIGN KEY constraint failed".
- Windows shows the notices of an app that was only copied, not installed. A click on one opens its session, also later in the notification center.
- `ANTHROPIC_BASE_URL`, auth tokens and custom headers reach Claude, so an internal gateway works.
- Keys typed quickly on a paired machine arrive in order.
- Terminal output goes only to the people in that terminal.
- Linux: stopping an agent also ends the processes it started when the computer's clock was set meanwhile.
