# Claude sessions

A Claude session in Owlroom is the real, installed `claude` CLI. Owlroom starts it, keeps it next to your other sessions, and shows it as a chat or as a terminal. It never uses `claude -p`.

Opening a session is the same as typing `claude` in that folder. Your sign-in, model, MCP servers, plugins, hooks and `CLAUDE.md` apply. Owlroom changes one thing: the [permission mode](#permissions-are-bypassed-by-default).

Owlroom adds only what it needs to manage the session: its id, and hooks that report what Claude is doing. It also passes what you set in Owlroom on purpose: a project's instructions and MCP servers, extra folders, and your [Claude CLI flags](agent-configuration.md#claude-cli-flags).

When Claude's usage limit is reached, the same session can go on with Codex or Antigravity: see [Claude, Codex and Antigravity in one session](switch-agents.md).

## Start a session

- **+** next to a project starts a session in the project's folder, on the branch that is checked out there. Start as many as you like.
- Right-click a session and choose **New session** for another one. For a session with its own copy of the files, the entry is **New session on the same files**.
- Right-click a project or a session and choose [**New lead session**](lead-sessions.md) for a bigger piece of work. Claude splits it and opens the sessions it needs.

The first time in a folder, Claude Code asks whether you trust it. Owlroom shows this as a dialog, **Trust this folder?**, with the folder and the computer. **Trust folder** goes on and **Cancel** doesn't open the session. `Escape` puts the dialog away; **Show question** brings it back. Only the person at the computer that runs the session can answer.

Other questions that Claude Code asks at its start, such as its warning about skipped permissions, appear in the same place with Claude Code's own words. When Owlroom can't show a question, such as how to log in, it switches to the terminal and says "Claude Code asks something here". A Claude that only needs time to start leaves you in the chat.

## Permissions are bypassed by default

Owlroom starts Claude with `--dangerously-skip-permissions`. Claude then runs commands and changes files **without asking you**.

To change this, open **Settings → Claude → Open Claude with**:

- **Permissions bypassed** is the default.
- **My CLI settings** uses the mode from your own Claude Code settings.

The change applies to the next session you open or restart. For a session that runs, use **Permission mode** in [the + menu](#the--menu). A `--permission-mode` that you add under **Claude CLI flags** wins over this setting.

Two exceptions:

- **As root** on Linux or macOS, Claude refuses this mode. Owlroom opens it in `auto` mode and says so.
- **Code you have not trusted yet**, such as a pull request from a fork, never opens with permissions bypassed. See [Untrusted code](untrusted-code.md).

> [!WARNING]
> **Other people in your session**
>
> When you turn on [Remote](working-together.md) for a session, everybody who joins can make Claude run commands on your computer, without a question. Share only with people you would give a terminal.

## Chat and terminal

A session has two views of the same Claude. Switch with **Chat** and **Terminal** at the top right, or right-click the session and choose **Show as terminal** or **Show as chat**. Claude goes on working when you switch.

- **Chat** shows messages, what Claude does, and its questions as cards.
- **Terminal** shows Claude Code exactly as it draws itself, with all its keys and menus.

New sessions open as a chat. To change that, set **Settings → Claude → Open sessions as** to **Terminal**. Claude is the same in both.

Some commands of Claude Code, like `/config`, open a menu that only the terminal can show. Owlroom then switches to the terminal and says "Continue in the terminal". It goes back to the chat when you are done.

## Send messages

Type in the message box and press `Enter`. `Shift + Enter` starts a new line. `↑` brings back your last messages, and `↓` goes forward again, as in the terminal. In a text with several lines, use `Shift + ↑`.

What you typed stays in the box when you switch to another session. If a message doesn't reach Claude, it comes back into the box.

When somebody has a half-written text in the terminal of the same session, your message still goes in. Owlroom puts that text aside with Claude Code's own `Ctrl + S`, and Claude Code puts it back after your message. Only a shell command that starts with `!`, or a second text while one is aside already, makes your message wait.

### While Claude works

You can send more messages while Claude works. They wait in Claude Code's own queue and appear at the end of the chat. Claude reads them after the current work.

Everybody who has the chat open sees a message as soon as somebody sends it, with the name of the sender and "Waiting for Claude" under it. When several people send at the same time, the messages go to Claude one after another, in the order in which they came. A message that one of Claude's own agents wrote waits there too, as one line that opens.

You never have to send a message twice because Claude could not take it right then. It waits on the computer where Claude runs and goes in by itself. Everybody sees why it waits:

| Under the message | What it waits for |
|---|---|
| Waiting for Claude | Other messages go first, or Claude is working |
| Waiting until Claude's question is answered | Somebody has to answer the question, in the chat or in the terminal |
| Waiting until the side question is answered | Claude still answers a `/btw`. The message goes in after that |
| Waiting: someone is typing in the terminal | The text in the terminal's box has to be sent or cleared. **Open terminal** shows it |
| Waiting until Claude has started | Nothing to do |
| Waiting: Claude is not responding yet | Usually nothing to do. **Open terminal** shows what Claude does |

**Edit** and **Cancel** work there as well. A message comes back into the box only when it can't go in any more: Claude has ended, or the session is no longer shared with you.

When Claude's service fails, Claude Code tries again up to 10 times, which may take minutes. The chat then shows why, and the attempt: "529 Overloaded. Claude is trying again (3/10)". Messages that you send meanwhile wait in the queue. **Stop** ends the attempts.

- **Send now** under your waiting message stops the current work, and Claude reads the message at once. `Ctrl + Enter` (`⌘ + Enter` on macOS) sends what you are typing in the same way.
- **Edit** takes your waiting message out of the queue and puts it back into the box. `↑` in the empty box does the same with your newest one.
- **Cancel** takes it out, and Claude never gets it. Other people's messages stay in the queue in their order. On the computer where Claude runs you can edit and cancel everybody's. A message with pasted pictures can't be taken back, and neither can one that Claude has read already.
- **Stop**: while Claude works and the box is empty, the send button is a stop button. It ends the current work, not the session. `Escape` does the same.

### Side questions

`/btw` asks Claude something without a trace in the conversation, also while it works. The chat shows your question and the answer in a card above the message box. **Close** puts it away, for everybody in the session.

In the terminal the answer is a panel in place of Claude Code's input box, and everything for Claude waits behind it. So Owlroom closes that panel by itself:

- as soon as you send a message in the chat, once the answer is complete
- after 5 seconds when nobody has the terminal open. When the terminal has more of the answer than the chat, it only does so if something waits for Claude
- after a minute when somebody has the terminal open, and only if something waits for Claude

The card in the chat stays until somebody closes it. It shows as much of the answer as the terminal does. When there is more, **Open terminal** leads to it. Claude Code keeps only the last answer: `/btw` without a question opens it again.

### Messages between sessions

Claude can write to your other sessions. When the two sessions have different permission modes, Claude Code holds such a message until a person allows it. The chat of the sender then says so and names the other session. Click the name to go there. Claude Code's question stands in the chat of that session, and what you send there waits until it is answered: deliver the message or decline it. When nobody answers, the message expires, and the sender is told.

Claude can also ask to be told when another session is done. Then a line in the chat names that session and says that it has finished, with what it said last. Claude Code sends this by itself, for Claude: you don't have to do anything.

To have them delivered at once, give both sessions the same permission mode, or change **Messages from your other sessions** in Claude Code's `/config`.

### Pictures and files

Add files with **+**, drop them on the chat, or paste them. A message takes up to 10 files and 45 MB together. Pictures show as small previews. Click one to see it large and to save it.

A long text that you paste is folded in the box. Claude gets all of it.

### The + menu

| Entry | What it does |
|---|---|
| **Add files or photos** | Attaches files to the message (`Ctrl + U`, `⌘U` on macOS). |
| **Add folder** | Lets Claude use another folder too, with `/add-dir`. Claude Code's question about it comes up in the chat. Not for sessions on another machine. |
| **Slash commands** | Opens the list of commands. The box must be empty. |
| **Connectors** | Shows the session's [MCP servers](#mcp-servers-and-skills). |
| **Skills** | Shows the session's [skills](#mcp-servers-and-skills). |
| **Plugins** | Opens Claude Code's `/plugin`. |
| **Permission mode** | Changes how much Claude asks in this session: **Auto**, **Manual**, **Accept edits**, **Plan** or **Bypass permissions**. **Bypass permissions** is there only when the session started with it. It is the same as `Shift + Tab` in the terminal. |

While the mode isn't the one the session was started with, it stands beside the model under the message box. Click it there to change it back.

**Plugins**, **Add folder** and the permission mode wait until Claude is done. When Claude Code doesn't offer a mode, Owlroom says "Claude doesn't offer this mode here."

### Commands and names

- `/` lists Claude Code's commands and your skills. The ones that open the terminal are marked.
- `@` lists people first, then files and [artifacts](documents.md). A file name tells Claude which file you mean. For a session on another machine only people are listed. A person's name [tags that person](working-together.md#tag-people).
- The microphone writes what you say. See [Voice input](voice-input.md).

### MCP servers and skills

Type `/mcp` to see which MCP servers the session has, in a list like that of the Claude app. The ones of this project come first, then those of all projects, of your claude.ai account and of plugins. Each line says whether the server is on the web or on this computer, which program or site it is, and how it does: the number of its tools, an error, or a button to sign in.

Type `/skills` for the skills, in the same groups. Search them by name or description, and click one to write it into the message box.

Both open at once, also while Claude works, and send nothing to it. They are under **+** and, for the servers, in the right panel too. They work for Codex as well; Antigravity lists its servers but not its skills. For a session on another machine, `/mcp` and `/skills` open Claude Code's own pages in the terminal.

> [!NOTE]
> Claude Code tells nobody how the servers of a running session do. So Owlroom starts it a second time for a few seconds, with the same folder and settings, and asks that one. A server that failed there usually fails in the session too. After you change a server, Claude's own page is the place to connect it again: **Manage in the terminal**.

### Go on with an earlier conversation

Type `/resume` to see the earlier conversations in the session's folder, the newest first, also those that you had in a terminal without Owlroom. Search them by title or first message, and click one: Claude goes on with it in this session. The chat shows its messages, and a session that you haven't named yourself is called like it. When Claude already runs with that conversation in another session, the click opens that session.

The list has the 100 newest of this folder. **All projects in the terminal** opens Claude Code's own list, which has the others.

### Go back to an earlier message

Type `/rewind` when something went wrong. Choose the message to go back to, and what goes back:

| Choice | What happens |
|---|---|
| **Conversation** | Claude forgets that message and all after it. Its text comes back into the message box, so you can change it and send it again. Your files stay as they are. |
| **Conversation and files** | The files that Claude edited since then go back too. |
| **Files** | Only the files go back. The conversation stays. |

> [!WARNING]
> A file goes back whole. Later changes to it are lost, also yours. What a command changed, like `npm install` or a script, does not go back.

Claude has to be done first; stop it when it still works. The list has the last 50 messages, and it ends where the conversation was compacted. **Choose in the terminal** opens Claude Code's own menu. That one can also sum up a part of the conversation.

`/continue`, `/checkpoint` and `/undo` are other names for these two. Both lists are for Claude Code in sessions of this computer. Elsewhere the commands open the menu in the terminal.

### Under the message box

Under the box you see where Claude works, the model with its effort, and how full the conversation is. Click each to change it. Owlroom types the command into Claude for you, behind the chat.

- **Folder**: show it in Explorer, Finder or Files, open the repository's page, copy the path, or open a terminal there. **Change folder…** sends Claude to another folder with `/cd`. **Add folder…** lets it use one more, with `/add-dir`. Claude Code may ask whether you trust the folder; you answer in the chat. After a change the folder and branch here are the new ones.
- **Computer**, for a session on another machine or in WSL: start a session here or in another project.
- **Branch**: **Switch branch** lists the branches in the repository. When you choose one, Claude gets the message "Switch to the branch …" and does it, so that it can take care of changes you have not committed. You can also copy the name.
- **Agent, model and effort**: the group **Agent** hands the session to [Codex or Antigravity](switch-agents.md) and back. The list of models comes from the program that has the session, so it has the names, versions and effort levels that your account gets. For Claude, Owlroom types `/model` or `/effort`. Type `/model` without a name to open this menu. In a conversation that has begun, Claude Code asks whether you want to switch, because the other model has to read everything again. Owlroom shows that question in the chat.

For a session on another machine you can copy the path and the branch name. The rest is for the person at that computer.

#### How full the conversation is

The small bar beside the model shows how much of its context Claude uses. Click it for the details: what takes the space, such as messages, skills, memory files and tools, and what is left.

- The numbers and the limit come from Claude Code. They are different for each model, and follow your settings. Until Claude Code has told the limit, you only see how many tokens are used.
- The details come from Claude Code's own `/context all`. Owlroom asks for them when you open the panel the first time and Claude has nothing to do. The answer stays in the conversation and takes about 1,500 tokens. The button at the top asks again.
- **Auto-compact at** sets when Claude Code summarizes older messages by itself, with `/autocompact`. Claude Code saves it for this model in all your sessions. Only the person at the computer that runs the session can change it.

### More for a message

Right-click a message, or use its **…** button, to copy it, copy it as Markdown, or quote it in your next message. **Rewind…** on your own messages opens Claude Code's rewind.

<a id="fork"></a>

**Fork** opens a new session that goes on from this conversation. Use it to try another way and keep the first one.

- The new session knows the whole conversation so far, also what comes after the message you clicked.
- The two sessions are independent. What you write in one doesn't reach the other.
- Both work on the same files. The new one stands below the first in the sidebar, with "(fork)" behind its name until Claude gives it a title.
- You see **Fork** only on the computer that runs the session.

## Answer Claude

When Claude needs you, a card appears above the message box. The same question is open in the terminal, so you can answer in either place.

- **Question**: click an answer or press its number. When Claude asks several questions, use **Next** and **Back**, then **Send answer**. To answer in your own words, write in the message box. When several people see the questions, one that somebody has answered goes away for everybody, and the card shows who answered what. The last answer sends them all.
- **Plan**: read it, then choose **Approve** or **Keep planning**. To ask for a change, write it in the message box. Some plans also ask to run certain commands without asking again; the card lists them.
- **Permission**: **Allow** or **Deny** what Claude wants to run or use. For a long command, scroll to its end first. You see this card only when permissions are not bypassed.

A card can't show everything. When it says "Claude is asking in the terminal", click **Open terminal** and answer there.

## What the status means

A dot at the right end of a session's row says how it stands. Point at it to read it in words.

| Dot | Meaning |
|---|---|
| Red | Claude stopped with an error. |
| Yellow | Claude needs you: a question, a plan or a permission. |
| Purple | You were tagged. |
| Grey, blinking slowly | Claude works, or a helper that it started still does. |
| Grey ring | Claude is through, but a command that it started still runs, like a server or a long test. |
| Blue | Claude finished, and you haven't looked yet. |

No dot means that there is nothing new. The session in front of you has a dot too while something runs in it or it needs you. When several apply, the first one in the table shows. A folded project shows the most urgent dot of its sessions. The [Dashboard](dashboard.md) uses the same colours.

You also get a [notification](notifications.md) when Claude needs an answer, finishes or fails, unless you are looking at that session.

## The right panel

The right panel has three tabs: **Overview**, **Files** and **Changes**. It is open when the window is at least 1280 px wide and closed when it is narrower. `⌘/Ctrl + D` or the button at the top right shows or hides it. After that your choice stays, also when you switch sessions.

**Overview** shows, for the session in front of you:

- **Environment**: the computer at the right of the title, then the project's folder and the branch with the number of changed lines. Click the folder to open it, or the branch to see **Changes**. **Instructions** and **Memory** show [what Claude reads and remembers](#instructions-and-memory). **Connectors** opens Claude's own `/mcp`; it waits while Claude works. **Remote** lets [other people](working-together.md) into the session.
- **Human Team**: the people connected to this computer. It appears when the computer is shared or the session is on another machine. See [Human Team](working-together.md#human-team).
- **Tasks**: Claude's task list, four lines around the task in progress.
- **Background tasks**: agents and commands that Claude started and doesn't wait for, with their running time. Click one to see its place in the chat. **Manage in Claude Code** on a running one opens Claude Code's `/tasks`. The finished ones are folded, with the number that failed. The list follows Claude's own at the end of every turn, so a task that ended without a word is not left running here.
- **Files**: the project's files that Claude wrote or changed in this session, the newest first. Click one to open it. Right-click it to open it in your editor or to copy its path.

**Background tasks** and **Files** appear when there is something to show.

### Instructions and memory

Both open in a dialog, also while Claude works.

- **Instructions** are the texts that Claude reads when a session starts. **Everyone on this project** is `CLAUDE.md` in the project's folder (or `.claude/CLAUDE.md`, if that is the one you have), **Only me** is `CLAUDE.local.md` there, and **Personal instructions** is `~/.claude/CLAUDE.md`, for all your projects. Write in the box and choose **Save**. Nothing is lost when you click beside the dialog, and Owlroom does not write over a file that somebody changed meanwhile.
- **Memory** is what Claude saved about the project by itself, the newest first. **Ask Claude to edit** starts a message that names the note; say what to change and send it.

In a session on another machine you can read the project's instructions. That machine's personal texts and Claude's memory stay there.

## Leave, stop, close

- **Leave**: go to another session and Claude goes on working.
- **Close the window** while Claude works, while a [scheduled task](agent-scheduling.md) is waiting for its time, while **Share this machine** is on, or while you are connected to another machine: Owlroom goes to the system tray, Claude goes on, and everybody stays connected. You still hear when somebody tags you. Start Owlroom again, or click its tray icon, to get the window back. Otherwise closing the window ends Owlroom. The conversations stay.
- **Stop Claude** in the session's menu ends Claude Code for everybody in the session. The conversation stays. **Restart Claude** continues it.
- **Sleep** stops everything that runs for a session and keeps its files and conversation. See [Many sessions on small machines](many-sessions.md#sleep).
- **Archive** takes the session off the list and keeps its conversation, so you can restore it. The project's folder stays as it is. When the session has its own copy of the files, that goes and its branch stays, unless you turned on [**Delete branch on archive**](settings.md#delete-branch-on-archive).

## Idle sessions rest

Each Claude Code that runs holds memory, and so does every MCP server that it started. A session that nobody has used for 15 minutes therefore gives them back. It stays in the sidebar as it was, and goes on in the same conversation when you open it, when somebody writes to it, or when another Claude session sends it a message.

Claude Code must not lose anything by this. So a session keeps running when:

- somebody has it open, a text stands half-written in its box, or it is tagged or waited for,
- Claude works or asks something, or a session that it opened still runs,
- it has a background task, a scheduled job, a monitor, or a program that one of its commands started, such as a development server,
- it used a worktree, a helper with a name, or an MCP server that may remember something. Servers that only look things up, such as those of GitHub, Jira, Notion or Context7, don't count,
- the model, the permission mode or the folder was changed in it, or `/clear` or another command was used whose effect only lasts as long as Claude runs,
- another session wrote to it that Owlroom doesn't run, or it is controlled through Claude Code's Remote Control.

Claude sessions outside of Owlroom can't write to a session while it rests. To change the time, or to turn this off, open **Settings → Claude → Let idle sessions rest**.

## The session names itself

You don't have to name a session. Owlroom shows the first of these that it has:

1. The name you typed. To rename a session, double-click its name at the top, or right-click it and choose **Rename**.
2. The title that Claude Code gives the conversation. It appears after the first answer.
3. The first words of the first message.
4. "New session" with the time it was opened.

When a session has its own copy of the files, the branch of the copy starts with a made-up name. Claude's first title renames it too, once, as long as nothing was pushed. Owlroom never renames the branch in the project's own folder.

A [lead](lead-sessions.md) is called "Lead", and a session that it opened has the name the lead gave it. Claude's title doesn't replace these names, because the sessions use them to write to each other. You can still rename them.

## See who did what

**History** at the top of a session lists what people and Claude did, with names and times. See [History](working-together.md#history).

## Messages from elsewhere

Scheduled messages, the [`owlroom` CLI](cli-client.md), the mobile app and automatic CI fixes type into the same running session. If Claude is showing a question or a permission prompt, Owlroom does not press Enter for them, because that could approve something. The message fails with "Claude is waiting for an answer in its terminal".

## Sign-in and gateways

When Claude Code is not signed in, the session shows **Sign in to Claude**: use your Claude subscription, or an API key with an optional base URL. See [Authentication](authentication.md).

Unless you use an [API key saved in Owlroom](authentication.md#use-an-api-key), the CLI gets your sign-in and gateway variables unchanged: `ANTHROPIC_BASE_URL`, `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_API_KEY`, `ANTHROPIC_CUSTOM_HEADERS`, `CLAUDE_CODE_OAUTH_TOKEN`, `AWS_BEARER_TOKEN_BEDROCK` and `ANTHROPIC_FOUNDRY_API_KEY`. An internal gateway works the same way it does in your own terminal. See [Shell environment](shell-environment.md) for how Owlroom reads your shell profile. On Windows there is no profile capture, so set these as user environment variables, not in `$PROFILE`.

Owlroom adds two variables of its own when you have not set them.

`CLAUDE_CODE_DISABLE_OFFICIAL_MARKETPLACE_AUTOINSTALL=1`: without it, Claude Code clones its official plugin list from GitHub when a session starts, and on a machine that can't reach GitHub every session keeps trying. Plugins and marketplaces you already have keep working. To let Claude Code fetch the list by itself, set the variable to `0` in your environment, or add it once with `/plugin marketplace add anthropics/claude-plugins-official`.

`DiffEngine_Disabled=true`: .NET tests that use [Verify](https://github.com/VerifyTests/Verify) open a diff tool for each snapshot that doesn't match. In Git Bash that is often `vim.exe`, in up to five windows. When an agent runs the tests, these windows stay closed. The tests still fail, with the difference in their output. To get the windows back, set the variable to `false`. Codex and Antigravity get this variable, too. Tests that you run yourself in a terminal are not affected.

## Commands on Windows

Claude Code can run its commands in Git Bash or in PowerShell. For most accounts it takes PowerShell first, also when Git Bash is there. Many commands that Claude writes don't work in Windows PowerShell, and then it needs another turn to try again. So Owlroom starts a session on Windows with a few things settled:

- **Git Bash.** When [Git for Windows](https://git-scm.com/downloads/win) is installed, Claude runs its commands there (`CLAUDE_CODE_USE_POWERSHELL_TOOL=0`, and `CLAUDE_CODE_GIT_BASH_PATH` when you have not set it). It can still start `powershell.exe` from there. Without Git for Windows, everything runs in PowerShell, so installing it is worth it.
- **Python writes UTF-8** (`PYTHONUTF8=1`), so it doesn't stop at letters such as "ệ" or "→". `python -I` ignores this; it needs `-X utf8` as well.
- **Tools are found.** The folders of `cargo`, `dotnet`, `npm`, `bun` and WinGet come at the end of the `PATH` when they are not on it.

The right panel says under **Environment** which of the two Claude's commands run in.

What you have set yourself stays. To use PowerShell, set `CLAUDE_CODE_USE_POWERSHELL_TOOL` to `1` in your user environment variables or under `env` in Claude Code's `settings.json`. Owlroom also leaves PowerShell on when `defaultShell` in that file is `powershell`. Do this when you use skills that are written for PowerShell. A change applies to sessions that start after it.

PowerShell inside Git Bash may still lose Vietnamese and other letters, because it writes in the code page of Windows.

## What Claude sessions do not use

<a id="what-is-different-from-the-old-chat-view"></a>

Owlroom also has a chat view of its own for agents such as Codex. Some of its features are not part of Claude sessions:

- [Checkpoints](checkpoints-and-forking.md) and the cost and tokens of each message. Use [`/rewind`](#go-back-to-an-earlier-message) and Claude Code's own `/usage`.
- The settings under **Settings → Other agents**, and [pinned prompt](pinned-prompts.md) buttons.
- Owlroom's own agent tools (scheduling, artifacts, cards and file delivery). The [MCP servers](mcp-servers.md) that you turned on for the project are connected.
- [Factories](factories.md), because they need `claude -p`. They work with other agents.

Conversations with Claude from older versions stay readable: right-click the session and choose **Earlier chat**. New messages go to Claude Code.

A [CLI command](cli-client.md) or [scheduled task](agent-scheduling.md) that names a model or an effort level applies it to the session it starts.
