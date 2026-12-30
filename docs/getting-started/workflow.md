# Workflow

Work in Owlroom is a loop.

1. **Message**: say what you want Claude to build or fix.
2. **Check**: look at the changes and test them.
3. **Repeat**: send another message to improve the result.
4. **Merge**: bring the finished work into your main branch.

Every session you start from a project has its own copy of the code on its own branch. So you can run this loop for several tasks at the same time.

## Work on several tasks

1. Start one session for each task with **+** next to the project's name.
2. Switch between sessions in the sidebar, or press `⌘/Ctrl + K` and type a name.
3. Watch the dots in the sidebar. Yellow means that Claude needs an answer from you. See [what the dots mean](../features/claude-sessions.md#what-the-status-means).
4. Open the [Dashboard](../features/dashboard.md) to see everything that waits for you in one list.
5. Check and merge each session on its own.

To work on the same files with a second session, right-click the first one and choose **New session on the same files**. Both then change the same folder.

For a big list of work, let one session split it and open the others. See [Lead sessions](../features/lead-sessions.md).

## Use the terminal

`` ⌘/Ctrl + ` `` opens a terminal in the session's folder. Use it to run tests, start a dev server or run any other command. See [Integrated terminal](../features/integrated-terminal.md).

## Tips

- **Be exact.** The more Claude knows about the result you want, the better it gets.
- **Plan first** for big tasks. Choose **+**, **Permission mode**, **Plan** before you send the message. The plan then appears as a card in the chat, and Claude starts when you approve it.
- **Name files** with `@`. Type `@` and the start of a file name.
- **Add pictures and files** with `+`, by dropping them on the chat, or by pasting them.
- **Add a setup script** in the [project's settings](../features/per-repo-settings.md), so that every new session starts with its dependencies installed.
