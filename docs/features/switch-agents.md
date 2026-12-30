# Claude, Codex and Antigravity in one session

A session starts with Claude. When Claude's usage limit is reached, or whenever you like, the same session can go on with Codex or Antigravity, and later come back. You keep the chat, the folder and the branch, and you don't have to explain anything again.

If you never switch, nothing is different.

## What you need

- **Codex**: the `codex` command, signed in.
- **Antigravity**: the `agy` command, signed in.

You need only the one you want to use. If it is not on your computer, the menu says **Not installed**. Click it for the steps to install it. The session stays with Claude meanwhile.

Owlroom opens the real program of each company in the session's terminal, as it does with Claude Code. Your own sign-in, settings and MCP servers of that program apply, and Owlroom doesn't change its settings files.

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
- What only Claude Code has is hidden: the permission mode, how full the conversation is, Claude Code's commands behind `/`, **Change folder…** and **Plugins**. With Codex, `$` or `/` lists [Codex's own skills](slash-commands.md#in-a-codex-session) instead.
- When it asks something at its start, such as whether you trust the folder, its terminal opens by itself. When it asks later, such as whether it may run a command, the chat says **Codex is asking in the terminal**. Answer there. Owlroom never answers for you, and your messages wait.
- It asks before it runs commands exactly when Claude would have: see [permissions](claude-sessions.md#permissions-are-bypassed-by-default).
- [Scheduled messages](agent-scheduling.md) and the [`owlroom` CLI](cli-client.md) write to the agent that has the session.
- Messages from other Claude sessions don't reach it. The session that sent one is told why.
- A session that you [fork](checkpoints-and-forking.md) opens with Claude, with all that was said until then.
- It doesn't [rest](claude-sessions.md#idle-sessions-rest) when nobody uses it.

If the other agent doesn't start, you see the last lines it printed, with **Try again** and **Back to Claude**. The same two buttons are there when it ends later.

## When a session stays with Claude

The menu says why:

- **Lead sessions**: only Claude can steer other sessions.
- **Sessions with limited permissions**, such as reviews and plans: the others don't keep to the same limits.
- **[Code from forks](untrusted-code.md)** that you have not allowed yet.

Only the person at the computer that runs the session can switch. Everybody else sees who has it. Sessions of [`owlroom-server`](remote-workspaces.md) without the app stay with Claude.

## Codex or Antigravity on their own

You can still start a session with [Codex](providers/openai-codex.md) or [Antigravity](providers/antigravity.md) from the beginning. Those use Owlroom's own chat and can't be switched.
