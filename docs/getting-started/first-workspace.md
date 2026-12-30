# Your first session

This page takes you from an empty app to a first change made by Claude. You need [Owlroom and Claude Code](installation.md) first.

## 1. Add a project

Click **Add project** in the sidebar and choose a folder. Any folder will do, with or without git, like in an editor. Owlroom only looks at it: it makes no copy and changes nothing in it.

The project is called like the folder. When you have two with the same name, the second one also shows the folder above it, for example `work/app`.

## 2. Start a session

Click **+** next to the project's name in the sidebar. Owlroom starts Claude Code in the project's folder, the same as typing `claude` there in a terminal.

Under the message box you see the folder and the branch that is checked out. The right panel also shows the path. A project whose folder is in WSL has a terminal mark next to its name.

## 3. Answer the first question

Claude Code asks before it works in a folder it doesn't know. Owlroom shows the question as a dialog: **Trust this folder?**

Claude Code can read, change and run files in the folder, and files in it can run code without asking. Go on only if you trust what is in it.

- **Trust folder** starts the session.
- **Cancel** doesn't open it. You can use **Ask again** later.
- **Read Claude Code's guide** explains the question.

The first time, Claude Code can also show its warning about skipped permissions. See the next step.

## 4. Know what Claude may do

> [!WARNING]
> **Claude does not ask by default**
>
> Owlroom starts Claude with `--dangerously-skip-permissions`. Claude then runs commands and changes files without asking you first.

To let your own Claude Code settings decide, open **Settings → Claude** and set **Open Claude with** to **My CLI settings**. This applies to the next session you open. See [Permissions](../features/claude-sessions.md#permissions-are-bypassed-by-default).

## 5. Send a message

Type in the message box and press `Enter`. For example:

> Add a health check endpoint at GET /health that returns a JSON response with status and timestamp.

You see what Claude does while it works. You can write the next message before it is done. Claude reads it after the current work.

The chat is one view of the session. The two icons at the top right switch between **Chat** and **Terminal**. The terminal shows the same Claude as Claude Code draws it. See [Claude sessions](../features/claude-sessions.md).

## 6. Look at the changes

Open **Changes** in the right panel. It lists every file that changed. Click a file to see the difference.

To test the result, open a terminal with `` ⌘/Ctrl + ` ``. It starts in the project's folder.

When you are happy, commit the way you usually do, or ask Claude to commit or to open a pull request.

## Next steps

- [Work in a loop](workflow.md): message, check, repeat, merge.
- [See all your sessions](../features/dashboard.md) on the Dashboard.
- [Work with other people](../features/working-together.md) in the same session.
- [Set up a project](../features/per-repo-settings.md), for example its instructions and setup script.
