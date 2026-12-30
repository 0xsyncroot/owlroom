# Changelog

## Unreleased

- **Claude, Codex and Antigravity talk to Owlroom in messages now.** Until now Owlroom typed into a hidden terminal and read the answers from its screen and from files. Now it exchanges messages with the same installed program, as desktop apps do. An answer appears while it is written, a message can't get stuck in a text box or behind a menu, and it is known for certain what waits, runs or failed. Your sign-in, settings, MCP servers, plugins and hooks apply as before, and earlier conversations go on. Sessions no longer have a terminal view; pages such as `/config` or `/permissions` open in a terminal tab where you type `claude`.
- **Owlroom asks whether you trust a folder.** Before anything of a project runs, a card shows its commands, its MCP servers and what its settings allow, for Claude, Codex and Antigravity. Folders that you trust in the program already are not asked about again.
- **Questions of MCP servers are cards.** They were refused without a word before. A field that takes a number or a choice says so, and one that the server can do without may stay empty.
- **Each permission mode says what it does,** in the menu where you choose it. A session goes on in the mode that you chose last, also when you closed Owlroom right after that.
- **`/cd`, `/resume` and `/rewind` go on in the same session.** Claude starts anew behind it, with the same model, effort and mode.

- **One stuck message no longer blocks the ones after it.** While a message waited, for example behind a menu that was open in the terminal, everything you sent after it stood at "Waiting for Claude" without a reason, and it stayed like that when you cancelled or edited the first one. Now each message stands in the line, says why it waits and can be edited or cancelled. A cancelled one makes way at once.
- **A stopped message no longer haunts the terminal.** When you stopped Claude before it had answered, Claude put your message back into its box. Owlroom took that for the text of a person, put it aside for the next message, and it came back after each one. When the next message could not be compared letter by letter, it stayed in the box without Enter and everything behind it waited. Now the old message is taken out for good. It stays in the chat.
- **On Windows, Owlroom sees the terminal as it is.** The console of Windows draws one row after the other without a new line between them, and Owlroom's own copy of the screen moved such rows to the left. A letter of the message before could stay behind in the input box. Then the next message waited about ten seconds because "someone is typing", or for as long as `/config` or `/status` was open.
- **A screen that went wrong is drawn again by itself.** When the input box is not where it should be, or has letters in it that nobody typed, Owlroom lets Claude draw its screen anew and then sends the message. The console of Windows needs that after a message in Thai, for example.
- **A message is sent even when the terminal draws some letters differently.** Nobody typed in the box, so what stands there can only be the message.
- **A menu that was left open in the terminal no longer stops the chat.** After `/model`, `/config`, `/status` and the like, every message from the chat waited until somebody closed the menu there, and the chat said that Claude had asked a question. Now a message closes such a menu itself. While somebody uses the menu in the terminal it waits. Questions of Claude, such as whether it may run a command, are never closed.
- **A lead goes on with its sessions after a restart.** It could not find the sessions that it had opened before Owlroom or the computer was started again, and opened the same ones once more as "… 2". Now it finds them, and a message starts them where they were. One that a person stopped stays so, and Claude is told.
- **More kinds of text get through.** Text copied from Word, chats or file dialogs can hold invisible characters, which Claude Code wanted confirmed with a second Enter; they are left out now. After text in Thai, Lao, Arabic, Hebrew or Indian scripts, or some symbols, later messages could wait for ever. A message with tabs no longer looks as if it still waits after Claude has it.
- **Change the model or the effort while Claude works.** Both were gray in the menu until Claude was done. Now you can choose another one at any time: the work goes on, and its next step uses it.

## 0.3.6 - 2026-12-29

- **The dot stays while something runs.** The session you had open never had a dot in the sidebar, and a helper that Claude had started was forgotten as soon as Claude ended its own turn. So sessions at work looked idle. Now the open session has its dot too, and it beats until the last helper is through. When only a command still runs, like a server, the session has a grey ring. The Dashboard, the top of the session and the tray say the same.
- **`/resume` shows the earlier conversations.** Type it in the chat of any session, also a new one, and click a conversation of this folder to go on with it there. The chat shows its messages, and the session is called like it. Before, the terminal opened.
- **`/rewind` goes back from the chat.** Choose an earlier message, and whether the conversation, the files or both go back. The text of the message comes back into the box to change it. `/continue`, `/checkpoint` and `/undo` do the same as in Claude Code.

## 0.3.5 - 2026-12-29

- **Claude and Codex know who is talking.** While Remote is on for a session, each message comes with a note for the agent: who sent it, their role, whether they sit at your computer or another one, and when. The same goes for whoever approves a plan, answers a question or says no in the chat. You can ask later who decided what, also after the conversation was compacted or went from Claude to Codex and back. The chat shows only what was typed. Names and roles now go to Anthropic or OpenAI with the messages. While Remote is off, nothing is added.
- **The model menu says which version.** It lists the models that Claude Code, Codex or Antigravity itself offers to your account, such as Opus 5.6 or Sonnet 5.6, each with its own effort levels. The older ones are under **More models**. `/model` without a name opens this menu. When Claude Code asks whether to switch, the question comes up in the chat at once; before, nothing happened for ten seconds and then the terminal opened. The name under the message box changes right away, not with the next answer.
- **Another model for Codex and Antigravity without the terminal.** Choose it in the same menu. Owlroom starts the program again in the same conversation, and the session keeps the choice.
- **A lead starts with one message.** **New lead session** opens the session at once with a first message ready in the box: type your request in the marked place and send it. The rest tells Claude how to split the work, what to give each session, and to check the results; change it as you like. When others are connected, click the names of those who can help, and the message tells Claude to tag them with their questions. The dialog that asked for all of this first is gone.
- **A lead really shares the work out.** Nothing told Claude that it was the lead, so it often did all of the work itself. Now it opens a session for each task, ten at most, and does a single small task itself.
- **No more "Waiting for Mai".** After a tag, the chat, the top of the session, its row and the Dashboard said for whom it waited, often long after that was over. That is gone. The person who is tagged gets the notice and the purple dot, as before.
- **`/mcp` and `/skills` show lists in the app.** The MCP servers of the session stand by where they come from (this project, all projects, your claude.ai account, plugins), each with its tools, its error or a button to sign in. The skills stand in the same groups, with a search; click one to use it. Both open while the agent works. They are also under **+**, and **Connectors** is in the right panel.
- **Dropdowns look like the app on Windows.** Their lists had the square look of the system. Typing the start of a name still finds it.
- **Add a project while you schedule a task.** The list of projects ends with **Add project…**. What you wrote stays, and the new project is chosen.
- **Artifacts no longer disappear without a word.** On a Windows computer with a WebView2 older than 152 the entry was missing from the sidebar. It is there now, and says which version the computer has and what to install.
- **A new version says when the old one is still open.** On Windows, an older Owlroom that still ran next to the clock came back in place of the new one. Now the new one asks you to quit it first.
- **You can stop the usage data that Claude Code sends to Anthropic.** Claude Code reports how it is used and its own errors, also when your conversation goes to your own gateway. Turn off **Settings → Claude → Send usage data to Anthropic**. A few commands of Claude Code need it, like `/ultrareview`, so it is on at first. The [Privacy page](https://github.com/0xsyncroot/owlroom/blob/main/site/src/content/docs/privacy.mdx#which-data-goes-where) now lists which data goes where, for Claude Code, Codex and Antigravity.
- **The right panel says what Claude's commands run in on Windows**: Git Bash, or PowerShell where Git for Windows is missing.
- **The history can tell two people with the same name apart.** On the host, a short code beside each person from another computer says through which pairing they came. It stays the same when they change their name, and you can search for it. Paired machines don't see it.
- **An approved plan stands in the history as approved.** After an approval, Claude Code no longer says which plan it was about. So the history said that the plan was sent back, and Claude was not told who approved it. Both are right now.

## 0.3.4 - 2026-12-28

- **A new dialog for scheduled tasks.** Pick a day in Owlroom's own calendar, or choose how often a task repeats without writing cron: every few minutes or hours, every day, Monday to Friday, or on chosen days. The dialog shows the next three runs, and asks in plain words whether a run goes on in a session or starts a new one.
- **Templates for scheduled tasks.** Six tasks to start from, such as an overview of pull requests, a dependency check, or a lead that works through `TODO.md`. They stand on the **Scheduled** page while nothing is scheduled, and under **Templates** in the dialog.
- **Scheduled tasks for the same time start together.** Each waited for the one before it. Now up to three start side by side. Tasks for the same session still go in one after the other.
- **A scheduled prompt that starts with `/` runs as a command.** Owlroom put a note before every scheduled prompt, so Claude read `/review` as plain text. Now a command goes out as you wrote it, and other prompts come first, with the note after them. New sessions are named after the task, or after its prompt.
- **Closing the window no longer cancels scheduled tasks.** While a task waits for its time, Owlroom stays in the system tray. **Quit** in the tray menu ends it.
- **A scheduled task that worked again counts as healthy.** Its earlier failures stayed on the list as **Failing** after a good run.
- **When you stop sharing, a project's changes are closed, too.** The chat, the terminal and the files of a session closed at once, but a paired machine could still ask which files of the project had changed. Now it needs a shared session there. Whoever was connected reads that Remote is off, instead of an offer to start a session.
- **Artifacts work on Windows.** The library, the pages that Codex and Antigravity publish and `owlroom doc` were only there on macOS and Linux. They are on from the start. Microsoft Edge WebView2 has to be version 152 or newer, because only that can keep a page from reaching other addresses. Windows updates it by itself; with an older one, Settings says what to do.
- **The `/` menu lists the skills and commands that Claude Code really has.** They come from plugins, subfolders, parent folders and claude.ai, too, and are up to date each time you open the menu. In a Codex session, `$` or `/` lists Codex's skills.
- **Documents are called Artifacts.** The row in the sidebar, the library and the settings have the new name. Your documents, the `owlroom doc` commands and the agents' tools stay as they are.
- **Owlroom no longer opens Antigravity's sign-in page by itself.** With `agy` installed and nobody signed in, reading your usage opened it in the browser, and could leave an `agy` running. Now Owlroom first asks whether somebody is signed in, which opens nothing.
- **With a saved Anthropic API key, a session opens with the model version that the list shows.** "Opus" could be another version than the one beside its name, because Owlroom took Anthropic's own address for that of a gateway.
- **Text and icons on orange buttons are white.** They were almost black, also the arrow of the send button. Themes with another accent colour keep theirs.

## 0.3.3 - 2026-12-28

- **Owlroom is under the Apache License 2.0 from this version on.** It was under the MIT License. You may still use, change, share and sell it. New are a patent license and the rule that whoever passes on a changed copy says which files they changed. The license gives no right to the name Owlroom. Versions up to 0.3.2 stay under the MIT License.
- **Another machine sees changes only in the folders of your workspaces.** To show the changes of a file, a paired machine names the folder. Your computer took any folder, and could show a file that belongs to no workspace. Now it refuses every other folder. It also refuses a made-up commit to compare with, which could make git write over a file.
- **On Windows, a file name with a drive no longer leads out of its folder.** A name such as `C:notes.txt` could point past the workspace in the list of changes, and past its own folder in a community plugin or theme. Both are refused now.
- **On Windows, a click on Changes no longer closes the app.** The app ended at once and without a message, also in small projects. The part of it that takes orders from the window had too little working memory there (its stack). Now it has as much as on Linux and macOS.
- **Changes opens large projects quickly.** A click on **Changes** drew every changed file, and a click on a file drew all of its lines. With thousands of files, or one file of a megabyte in a single line, the app took gigabytes of memory and stood still. Now it loads and draws only what is near the part you look at. Very long lines and changes over 2 MB show their beginning and say so, and new files with very many lines wait for a click, too.
- **A file you click in Changes stands at the top.** It stood a little too low, below the end of the file before it.
- **Changes shows files with accents in their names.** A name such as `tài liệu.md` stood there as numbers, and its changes stayed empty.
- **The chat says when another session has finished.** Claude can ask to be told about it. The notice stood in the chat like a message from you, in English for Claude, with **Send now**, **Edit** and **Cancel**. Now it is a short line that names the other session and says that it is done.
- **Cost and Tokens on the dashboard open with their numbers.** A click on either opened a window without a chart or a list. Now both show each day by model, provider or project, and the sessions that took the most. The totals are those on the tiles.
- **The lists behind the dashboard's numbers call a session by its name.** They named only its folder, so all sessions of a project looked the same.

## 0.3.2 - 2026-12-27

- **Tests that an agent runs no longer open vim.** .NET tests that use Verify open a diff tool for each snapshot that doesn't match, and in Git Bash that was `vim.exe`, in up to five windows. Now they stay closed when Claude, Codex or Antigravity runs the tests. The tests still fail and say why. A session gets this when it starts again.
- **The sign that Claude works turns smoothly.** The four dots beside "Running a command" and in the round button that goes to the end of the chat jumped once a second. Now they turn evenly, with 15 pictures a second instead of 60, because a computer without a graphics card has to work for each one. They stand still while the window is hidden.

## 0.3.1 - 2026-12-26

- **Messages between sessions no longer look stuck.** When a session or a helper sent several messages and Claude took them all at once, only one of them went away. The others stayed at **Waiting for Claude**, though Claude had read them. Each now also stands on its own in the chat.
- **A side question no longer holds messages up.** The panel of Claude Code's `/btw` hides its input box, and every message waited until somebody pressed `Esc` in the terminal. Now the chat shows the question and the answer above the message box, with a **Close** button. Owlroom closes the panel in the terminal itself when a message waits behind it or nobody has the terminal open, and the answer stays in the chat.
- **The chat says what became of a message to another session.** Claude Code's notes about a message that was held, allowed or declined stood there like something that you had typed, with "Waiting for Claude", **Edit** and **Cancel**. Now each is a line of its own that names the other session. When a session has to decide about such a message, the question stands in its chat, too, and no longer only in the terminal.

## 0.3.0 - 2026-12-26

- **One session, three agents.** When Claude's usage limit is reached, the same session can go on with Codex or Antigravity, and come back to Claude later. The conversation goes with it, so you don't open a new session or explain anything again. Each runs as its own real program. Click the model under the message box to switch at any time. A session still starts with Claude, and Owlroom never switches by itself.
- **The chat takes messages again after a restart.** After you closed Owlroom and opened it again, the chat of a session could refuse every message until you opened its terminal once. Now it sees that Claude is ready also when old messages look like a question, and joins a session again that it lost. A message that you send while Claude starts waits in the chat and goes in by itself, and **Starting Claude** also shows while the folder is still being prepared.

## 0.2.0 - 2026-12-26

- **Sign in to Claude in the session.** When Claude Code is not signed in, a session now shows two ways: your Claude subscription, or an API key.
- **API key with your own base URL.** Use a key from the Claude Console or from a gateway. **Settings → Claude → Sign in with** switches between the key and your Claude Code sign-in.
- **A session no longer stays at Starting** when two parts of the app prepare its folder at the same time.
- **Nobody opens a session on your computer by mistake.** People on other machines write in the sessions that are there. Their app has no **+** and no **New session** for your projects any more, and your computer refuses a click in an older app or on a paired phone. Commands, scheduled tasks and factories work as before. A server without a screen still lets everybody start sessions.
- **A background task that is over no longer looks like it runs.** Claude Code gives no result for a watch that ran out of time, and one note for several tasks after a restart. Owlroom now understands both, and takes over Claude's own list at the end of every turn.
- **A message from one of Claude's agents looks like one while it waits.** It stood in the chat as raw `<agent-message …>` text with "Waiting for Claude", and stayed there after Claude had read it.
- **Sharing stays on after a restart or an update.** Every start turned off **Share this machine** and Remote for each session and project, so you had to set them all again. Now they are as you left them, and paired machines connect again by themselves. Only **Stop sharing** ends it. The first start of this version still begins with everything off, because older versions did not keep it.
- **Overview is one row shorter.** The computer of a session stands beside the title **Environment**, not in a row of its own.
- **The buttons at the bottom of the sidebar say what they do.** Connect, Share, Usage and Help have a word under a clearer icon. While your computer is shared, the button says **Sharing** and has a green dot.
- **See how fast the way to another machine is.** A connected machine shows its network delay next to its name, such as **24 ms**. The log also says how long each part of a message takes: the network, the line in front of Claude, typing, and Claude's first words.
- **A large file no longer holds up messages.** While you sent or opened a large file on another machine, messages and terminals there waited until it was through. Now the file goes in parts, and they go in between. Both machines need this version.
- **A long answer is not sent again from its start.** While Claude wrote, everybody who read along got the whole text with every new line, so a long answer became slower and slower. Now only the new words go out: 40 KB in place of 580 KB for an answer of 18 KB.
- **A terminal takes about half the processor time.** While Claude worked, every line between the first and the last change was built again, many times a second. Now only the lines that changed are, and output that runs by is drawn at most 30 times a second, less often on a slow computer. What you type still shows at once.
- **Claude's commands fail less on Windows.** Claude Code prefers PowerShell there, where commands failed six times as often as in Git Bash in the sessions we looked at. A session now uses Git Bash when Git for Windows is installed, Python writes UTF-8, and tools such as `cargo` and `dotnet` are found. So Claude spends fewer turns on trying again. Your own settings still win.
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
