# Lead sessions

A lead session is a Claude session that shares work out. You say what you want done. Claude decides how to split it, opens a session for each part, talks to them and checks what they did.

Claude Code does this work itself. Owlroom shows you the sessions and brings people to the questions they are asked.

## Start a lead

1. Right-click a project, or click **…** next to its name, and choose **New lead session**. The menu of a session has it too.
2. The message box has a first message ready. The place for your request is marked, so just type what you want done. **Shift+Enter** starts a new line.
3. Send it.

One task, a list or a whole feature will do as a request. This is the message with one filled in:

```text
Round the prices to two digits, close the hole in the sign-in, and write a README for both.

How to work, when this is more than one small task:
1. Look at the project first, then split the request into at most ten separate tasks.
2. Open a session for each task. Tell it the goal, which files it may change and how to check the result.
3. No two sessions change the same file. A task that needs the result of another starts after it.
4. Check each result yourself. When something is missing, send it back to that session.
5. At the end, tell me what is done, how it was checked and what is left.
```

Claude gets exactly what stands in the box. Change or delete any line before you send it.

Owlroom also tells Claude that it is the lead, so that it shares the work out when you delete these lines too:

- Two or more tasks get a session each, also when they are small. A big task is split into parts.
- Claude opens ten sessions at most and gives one session several tasks when there are more. Ask for another number if you want one.
- One small task or a question Claude does itself.

You can also say how to split the work, which sessions to open or whom to ask. Claude follows your message.

A lead works in the project's folder. When you start it from a session that has its own copy of the code, it works on the files of that session. You can start a lead only on your own computer, and only with Claude.

### Without a lead

Any Claude session that you started can open others, but only when you ask for it. Write what you want, such as "open a session for each of these three tasks". The new sessions stand below it in the sidebar.

## Bring people in

A lead needs nobody else. When others are connected to your computer, their names stand above its first message, after **Claude can ask**:

1. Click the people who can help. Each one gets a line in the message, such as `- Mai: business rules`, below a line that tells Claude to tag them when a question is theirs. They hear nothing before that. The text after the name is their role. Write there what they know about.
2. When they don't see the sessions yet, **Turn on Remote** stands below. It opens the lead and every session it opens to them. This needs **Share this machine**. See [Working together](working-together.md#remote-for-several-sessions).

Click a name again to take the line out. Later you can tag anybody with `@` in a message.

## While it works

- The sessions that a lead opens stand below it in the sidebar. They work on the same files as the lead. Fold them with the arrow on the lead's row.
- They are normal Claude sessions. You can open one, read along, write to it and answer its questions. Each has its own name, so that the lead and the others can write to it.
- The top of such a session has a link back to its lead.
- The lead's chat shows each session it opened and the messages between them.
- When Claude needs a person, it names them. That person gets [a notice](working-together.md#tag-people).
- **History** in the lead has **Include sessions it opened**, to see who decided what in all of them.

> [!NOTE]
> Each session is a Claude Code process of its own. It needs memory and uses your plan's limits. See [Many sessions on small machines](many-sessions.md).

## Stop a lead

Right-click the lead and choose **Stop Claude**. When sessions that it opened are still running, Owlroom asks what to do:

- **Stop all** stops the lead and its sessions.
- **Only this one** stops only the lead. The others go on.

Stopping keeps every conversation. **Restart Claude** continues it.

## After a restart

When Owlroom or the computer was started again, open the lead and tell it to go on. A message of the lead starts the sessions that it had opened, each in its own conversation. One that a person stopped stays so until somebody opens it, and the lead is told.

## Lead sessions and factories

A [factory](factories.md) also gives work to several agents. It has a board, fixed roles and reviews, and it works with agents other than Claude. A lead session has none of that: it is Claude Code with one more tool, and Claude decides how to work.
