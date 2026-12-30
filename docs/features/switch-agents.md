# Claude, Codex and Antigravity in one session

A session starts with Claude. When Claude's usage limit is reached, or whenever you like, the same session can go on with Codex or Antigravity, and later come back. You keep the chat, the folder and the branch, and you don't have to explain anything again.

If you never switch, nothing is different.

## What you need

- **Codex**: the `codex` command, signed in.
- **Antigravity**: the `agy` command, signed in.

You need only the one you want to use. If it is not on your computer, the menu says **Not installed**. Click it for the steps to install it. The session stays with Claude meanwhile.

Owlroom starts the real program of each company and speaks with it directly, as it does with Claude Code. There is no terminal: you see and answer everything in the chat. Your own sign-in, settings and MCP servers of that program apply, and Owlroom doesn't change its settings files.

## Switch

Click the model under the message box. The group **Agent** at the top lists Claude, Codex and Antigravity, with a check mark at the one that has the session.

Choose another one. Owlroom ends the current program, starts the other, and shows "Handing over to Codex". You can already type: the message goes in once Codex is ready. A line in the chat says who goes on from there.

- **When the agent is still working**, waits for your answer, or has something running in the background, Owlroom asks first. **Stop and switch** ends that work. **Stay with Claude** changes nothing.
- **When a usage limit is reached**, a card above the message box offers the other agents that you have, and says when the limit resets if Claude said so. It does not appear when no other agent is there.
- **When Claude's limit has reset**, a card offers **Back to Claude**.

Owlroom never switches by itself.

## What the next agent knows

It gets the conversation up to then: what you wrote, what was answered, and which commands were run, each with who did it. For a session with Remote on, that includes [who sent each message](working-together.md#what-claude-knows-about-people). A long conversation starts at its last summary. When it is longer than the agent can take, the oldest part is left out. The agent is told so, and where it can read all of it.

An agent that had the session before goes on in its own conversation, and only gets what is new.

Claude's own conversation file is not changed. At the first switch Owlroom makes a copy, and the session goes on in that.

## While another agent has the session

- The chat, files, tags, voice input and the people on other machines work as before.
- The model and the effort are in the menu under the message box, as [the program itself lists them](claude-sessions.md#under-the-message-box). Codex and Antigravity take another model only at their start, so Owlroom ends the program and starts it again in the same conversation. It has to be done with its work for that. The choice stays with this session.
- What only Claude Code has is hidden: how full the conversation is, Claude Code's commands behind `/`, **Change folder…** and **Plugins**. With Codex, `$` or `/` lists [Codex's own skills](slash-commands.md#in-a-codex-session) instead.
- Its questions stand in the chat, such as whether it may run a command. Owlroom never answers for you. A question that Owlroom doesn't know is refused, never allowed.
- It asks before it runs commands exactly when Claude would have: see [permissions](claude-sessions.md#permissions-are-bypassed-by-default). You can change that behind **+**, under **Permission mode**. Codex has **Auto** and **Manual**. Antigravity also has **Accept edits** and **Plan**. **Bypass permissions** is only there when the session was started with it, and Antigravity keeps it then.
- A message that you send while it works waits in the chat, and you can take it back until the agent has it. Codex takes it after its next step, Antigravity when it is done.
- [Scheduled messages](agent-scheduling.md) and the [`owlroom` CLI](cli-client.md) write to the agent that has the session.
- Messages from other Claude sessions don't reach it. The session that sent one is told why.
- A session that you [fork](checkpoints-and-forking.md) opens with Claude, with all that was said until then.
- It doesn't [rest](claude-sessions.md#idle-sessions-rest) when nobody uses it.

## The first time in a folder

A project can bring files that make an agent run commands by itself, such as hooks and MCP servers. Before Codex or Antigravity starts in a folder for the first time, Owlroom shows what the project brings for it and asks **Trust this folder?** Nothing runs before you say yes, and only the person at that computer can.

- Your answer counts for this agent, on this computer. A yes for Claude is not one for Codex.
- You are asked once for each folder. A server that the project brings later starts without a new question, and so does a hook for Antigravity.
- If you told Codex itself not to trust the folder, that stands. Codex starts and leaves out what the project brings, also the variables that files such as `.env` set.
- Owlroom keeps the answer itself. It writes nothing into the settings of Codex or Antigravity.
- A folder that you trust in the program already is not asked about again.
- The question also names variables in files such as `.env` that change what the agent does. They can't name another place for your own settings of it.
- Hooks for Codex that a project brings run only after you have accepted them in Codex itself.

## What they can't do here

- A yes counts once. They ask again the next time, also for what you could allow for longer in their own terminal.
- When you deny something, neither is told why. Write it in your next message.
- Codex and Antigravity have commands of their own that only work in a terminal. Owlroom says so when you send one. `/compact` works with Codex.

## When it doesn't start

If the other agent doesn't start, you see its version, its exit code and the last lines it printed, with **Try again** and **Back to Claude**. The same two buttons are there when it ends later.

## When a session stays with Claude

The menu says why:

- **Lead sessions**: only Claude can steer other sessions.
- **Sessions with limited permissions**, such as reviews and plans: the others don't keep to the same limits.
- **[Code from forks](untrusted-code.md)** that you have not allowed yet.

Only the person at the computer that runs the session can switch. Everybody else sees who has it. Sessions of [`owlroom-server`](remote-workspaces.md) without the app stay with Claude.

## Codex or Antigravity on their own

You can still start a session with [Codex](providers/openai-codex.md) or [Antigravity](providers/antigravity.md) from the beginning. Those use Owlroom's own chat and can't be switched.
