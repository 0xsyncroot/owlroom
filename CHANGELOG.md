# Changelog

## Unreleased

- **The buttons at the bottom of the sidebar say what they do.** Connect, Share, Usage and Help have a word under a clearer icon. While your computer is shared, the button says **Sharing** and has a green dot.
- **Owlroom has its own notification sound.** An owl calls three times, so you no longer take it for Windows or another program. It replaces **Default** on every system; sounds that you chose yourself stay. When several sessions call at once, you hear it once, and the volume setting now works for it on Windows too.

## 0.1.0 - 2026-12-26

- **Messages wait instead of coming back.** When Claude asks something, somebody types in the terminal or others are first, a message stays in the chat and goes in by itself, in order. Everybody sees why it waits, and its sender can edit or cancel it. This also holds for people on other computers, and when their connection breaks for a moment. A message comes back only when Claude has ended or the session is no longer shared with you.
- **"Someone is typing in this session's terminal" when nobody was.** On some Windows computers the terminal shows the grey hints of Claude Code, such as "Press up to edit queued messages", like typed text. Owlroom took them for somebody's text and sent nothing, also no `/compact`. Now it knows them by the cursor.
- **No message is given back because of an older one.** When somebody stopped Claude before it answered, or its service failed, Claude Code put that message back into its box. Then every new one waited 30 seconds and came back with "Your message did not reach Claude", also `/compact`, until somebody cleared the box in the terminal. Now the next message goes out at once.
- **The chat shows when Claude's service fails.** Claude Code tries again for minutes, and only the terminal said so. Now the chat and the dashboard show the reason and the attempt, such as "529 Overloaded. Claude is trying again (3/10)". When a conversation is full, the chat says that `/compact` or `/clear` helps.
- **Open a file in its own program.** The menu of a file has **Open in default app**: a web page opens in your browser. On another person's computer it is **Open in browser**, which opens the file in yours, with its styles and pictures, and leaves no copy on your drive. **Open** is gone from the menu of a file that is open already, where it did nothing.
- **Idle sessions give their memory back.** Before, every Claude Code and all its MCP servers ran on until you closed the session. Now one that nobody has used for 15 minutes rests, and goes on in the same conversation when somebody opens it or writes to it, also another Claude session. One that may lose something keeps running. Change the time under **Settings → Claude → Let idle sessions rest**.
- **No extra program after each step of Claude.** Owlroom started a small one whenever Claude had used a tool, which made computers with several sessions stutter.
- **Edit or cancel a message that waits.** Both stand under it, and Claude Code takes it out of its queue. `↑` in the empty box brings back your last message, as in the terminal.
- **The chat before a summary is still there.** After `/compact`, or when Claude Code summarized the conversation by itself, the older messages were missing in the chat.
- **No message stays at "Waiting for Claude"** when Claude has read it. This happened with messages from other sessions.
- **Windows: Copy path gives an ordinary path.** It began with `\\?\` before.
- **Change your name and pick an emoji** in the Human Team: point at your row and click the pencil. Everybody sees it at once. Whoever shares the computer can do it for all people.
- **A message that waits shows who sent it**, also when it was typed in the terminal. Your own says "You".
- **See who is there in the Human Team.** A small sign at each person shows who is at the computer, who stepped away and who closed the app. The lines with the sessions they look at are gone.
- **How full the conversation is** stands beside the model. Click it to see what takes the space, and to set when Claude Code summarizes older messages. The numbers and the limit come from Claude Code.
- **Menus for the folder, the computer and the branch** under the message box: show the folder, open the repository's page, copy the path, change or add a folder, open a terminal, start a session elsewhere, switch the branch. The commands go to Claude Code behind the chat.
- **All changes beside the chat.** Click a file under **Changes**, and all changed files stand below each other: added lines green, removed lines red, changed words marked, and the unmodified lines between them one click away. Before, one file at a time took the chat's place.
- **A file in full takes the whole width**, also the right column's, and the words in tables are no longer broken letter by letter.
- **Less work with many sessions.** When one session started or finished, the app asked for the tasks of all sessions of the project again, also from the other computer when it was shared. Now it asks only for that one, and not at all for sessions of Claude Code.
- **Less flicker.** The app opens in its own colour instead of white. The chat stays in sight until the terminal is drawn, and rows, tabs and files change at once.
- **Files of another computer take less memory.** They are never written to your drive unless you download them.

## 0.0.3 - 2026-12-25

- **Files open beside the chat.** **Expand** gives a file the whole width, and **Show session** brings the chat back.
- **Markdown and web pages are shown as they look.** The eye shows the file, and the code button beside it shows its source.
- **People on other computers can look at the project's files** in a session you share: go through the folder, open a file, save a copy. They can't change files there.
- **Long messages are sent.** Before, a text higher than the terminal's window was refused with "someone is typing in this session's terminal".
- **Ask for sessions in any chat.** When you write "open three sessions for this", Claude can open real sessions, which stand below yours in the sidebar. Before, only a lead session could.
- **What helpers do is in the right column.** Background agents that run for minutes were missing there, and their reports stood in the chat as raw text.
- **A question that somebody answered goes away for everybody**, one by one, and the card shows who answered what.
- **Claude's questions to the team** are formatted in the chat.
- **Instructions and memory** are two entries in the right column now, and each opens in the app. Before, a click only opened `/memory` in the terminal view, and the chat showed nothing. You can edit the instructions there, and see what Claude remembers about the project.
- **A new session opens in the chat and stays there.** Before, it jumped to the terminal and back when Claude needed more than 2.5 seconds to start.
- **Messages with pictures arrive on a busy computer.** Claude Code may need seconds to read a picture. Owlroom waited two, and then said "someone is typing" although nobody was.
- **You stay in the Human Team when you close the window.** Owlroom goes on in the system tray while you are connected to another computer, so you hear at any time when Claude or somebody tags you. Whoever isn't connected is shown as **Away**, can still be tagged, and is told when they are back.
- **A click on a notice opens its session** also when Owlroom wasn't running, once that computer is connected.
- **Pairing again with a computer you know** keeps you the same person there. Before, you could become "Mai 2".
- **History** begins with the newest entry.
- **Everybody sees a message as soon as it is sent**, with the name of its sender. Before, the others saw it when Claude had taken it, which took seconds when many people sent at the same time.
- **A half-written text in the terminal no longer blocks a message.** Owlroom puts it aside with Claude Code's own `Ctrl + S`, and Claude Code puts it back after the message.

## 0.0.2 - 2026-12-25

- **Windows:** Owlroom brings Microsoft's Visual C++ files with it. 0.0.1 did not open on a computer without them.
- **Windows without internet:** a second download, with `offline` in its name, brings Microsoft's WebView2 with it. Owlroom installs it when it is missing.
- **Chat:** a sentence that Claude writes before a long command is no longer shown twice while it works.
- **Several people at once:** when several people wrote into one session on a busy computer, somebody could be told "Someone is typing in this session" though nobody was.

## 0.0.1 - 2026-12-25

The first release: many Claude Code sessions in one window, for you or your team.

- **Work in any folder**, with or without git. Owlroom makes no copy and no branch.
- **Chat or terminal** for the same session. Claude's questions, plans and permissions are cards in the chat.
- **See who needs you.** One dot for each session: working, finished, waiting or failed.
- **A notice in the corner of the desktop** when Claude is done or needs you, and when somebody tags you.
- **Work together.** Share a session or a project with people on paired machines. Nobody sees a session before you share it.
- **Lead sessions.** Give Claude a list of work, and it gives each part to another session.
- **Your own Claude Code.** Owlroom runs the `claude` you have installed, with your settings. Sessions open with `--dangerously-skip-permissions`; you can change that under Settings → Claude.

If you used Coclaude before, your sessions and settings are still there. [Read this before you install](https://github.com/0xsyncroot/owlroom/blob/main/site/src/content/docs/getting-started/installation.mdx#from-coclaude-or-claudette).
