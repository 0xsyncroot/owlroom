# Many sessions on small machines

Owlroom is made to run many sessions at once, also on a small or virtual machine without a graphics card.

## What the app does

- **Lists draw only what you see.** Hundreds of sessions in the sidebar or on the Dashboard cost about as much as the rows on your screen.
- **No hidden terminals.** In the chat view Owlroom does not draw a terminal in the background. It draws one only for the session whose terminal you look at.
- **A terminal draws only what changed.** Lines that look the same stay as they are. Output that runs by is drawn at most 30 times a second, and less often when your computer needs long for one drawing. The answer to a key you press never waits.
- **Moving signs change once a second**, all together, and stop when the window is hidden. Without a graphics card, the processor paints every frame, so fewer frames matter.
- **No blur or other effects** that need a graphics card.
- **Less memory when hidden.** On Windows the app asks WebView2 to give memory back while its window is hidden or minimized. Your sessions go on.

You don't have to turn anything on.

## What a session needs

Each session that runs is a Claude Code process of its own. Most of a session's memory goes there:

| | Memory for each session |
|---|---|
| Claude Code | roughly 60 to 170 MB |
| Owlroom itself | 2 to 4 MB |

We measured this on one Windows PC. On yours it can be different.

Owlroom can't make Claude Code smaller. It can only end the ones you don't need now, see [Use less](#use-less).

Builds and tests that Claude runs, and MCP servers, come on top. On a small machine they often need more than Claude Code itself.

A session starts its Claude Code when you open it. A session that you only see in the list, and have not opened since Owlroom started, uses no memory for Claude Code.

## Use less

### Stop

Right-click a session and choose **Stop Claude**. This ends its Claude Code and keeps the conversation. Open the session again and restart it to go on.

### Sleep

Right-click a session and choose **Sleep** when you don't need it for a while. Sleep also covers the sessions below it, which work on the same files. It

- ends their Claude Code, also in the middle of work;
- closes their terminals;
- stops checking the pull request and the CI state;
- holds its scheduled messages.

The files, the branch and the conversation stay. The session sleeps until you open it or choose **Wake**, also after a restart of Owlroom. When you open it, Claude goes on with the same conversation. A message from the command line wakes it too.

To hide sleeping sessions, open the view menu at the top of the sidebar and choose **Hide sleeping**.

Sleep is only for sessions on your own computer. See [Sleeping workspaces](parallel-agents.md#sleeping-workspaces) for the details.

### Sleep idle sessions

This frees the memory of all sessions that nobody uses now. Right-click a project, or the empty space in the sidebar for all projects, and choose **Sleep idle sessions**. The number behind it says how many there are. The entry is missing when there are none.

Owlroom never does this by itself. You choose the moment.

A session is idle when it has no dot, nothing runs in it and nobody waits for it. So Owlroom leaves alone

- the session you have open, and those that somebody else looks at;
- sessions with text, files or messages that you haven't sent;
- sessions with a command in a terminal or a background task;
- [leads](lead-sessions.md), the sessions they opened, and [forks](claude-sessions.md#fork);
- sessions of a [factory](factories.md).

Sessions that are nested under another one sleep together with it, so one that is in use keeps the others awake.

### Archive

**Archive** also frees the disk space of a session that has its own copy of the files. **Settings → Git and worktrees** shows how much space the copies take.

## If it is still slow

- Look at the memory first. When the system starts to swap, everything gets slow. Put sessions to sleep.
- Use the chat view for sessions that print a lot. Drawing a terminal is more work than showing the chat.
- Turn on reduced motion in your system's settings. The signs then stand still.
