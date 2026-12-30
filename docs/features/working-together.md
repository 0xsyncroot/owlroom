# Working together

Several people can work in the same Claude session, each on their own computer. The session runs on one computer, the **host**. The others see it live and can type in it.

Nobody sees your Claude sessions until you turn on **Remote** for them.

> [!WARNING]
> **What others can do**
>
> People on paired machines can read the whole conversation and every file in the project's folder, type and run commands here.
>
> By default Claude does not ask before it runs a command. Let in only people you would give a terminal on your computer.

## Let somebody in

You do this on the computer that runs the session.

### 1. Share the machine

1. Click **Share** at the bottom of the sidebar. While it is on, the button says **Sharing** and has a green dot.
2. Copy the **connection string** and send it to the other person. It looks like `owlroom://work-laptop.local:7683/aBcDeFgH1234`.

Treat this string like a password. Anyone who has it can connect. **Reset pairing** in the same window makes a new one and disconnects everybody.

### 2. Turn on Remote

Click **Remote** at the top of the session and turn on **This session**. You can also right-click the session in the sidebar or on the Dashboard.

If the machine isn't shared yet, the same place has the button **Turn on Share this machine**.

### 3. The other person joins

1. In Owlroom on the other computer, click **Connect** at the bottom of the sidebar.
2. Paste the connection string. On the same network the computer also appears under **Nearby**; there you enter only the last part of the string, the pairing token.
3. Check **Your name**. It starts as the name of the computer.
4. Add **Your role** if you like, for example `BA`. Others then see you as "Mai - BA".
5. Click **Connect**, or **Pair** for a machine under **Nearby**.

Your computer now appears in their sidebar with its projects and the sessions they may see. A click opens one.

### What they see in the sidebar

- Every computer is a group: **This machine** first, then the paired ones. Click a header to fold its group.
- Each group scrolls by itself, so a computer with many sessions doesn't push the others away.
- The header shows how many sessions there are, and how many wait for an answer.
- What you haven't shared is behind a line such as "3 not shared with you". **Show** lists it, but your Claude conversations there stay hidden.

Name and role can have up to 40 characters each. They are what people typed; Owlroom does not check them. You can change them at any time, see [Names and emoji](#names-and-emoji).

See [Remote machines](remote-workspaces.md) for connections, servers without a screen and security.

## What each person can do

| | Host | Others |
|---|---|---|
| Read the conversation and the history | Yes | While Remote is on |
| Send messages, pictures and files | Yes | Yes |
| Answer questions, plans and permissions | Yes | Yes |
| Stop the work, or stop and restart Claude | Yes | Yes |
| Look through the project's folder and open its files | Yes | While Remote is on |
| Change files in the file editor | Yes | No, ask Claude |
| Start new sessions in the host's projects | Yes | No |
| Answer **Trust this folder?** and the other questions before a session starts | Yes | No |
| Go on with an earlier conversation with `/resume` | Yes, with all of the folder | Only with those that shared sessions have now, and earlier ones in which somebody from a paired machine wrote. An earlier one is left out when a session that isn't shared, or that was deleted, ever had it, or when you wrote there last while it wasn't shared. On a [server](remote-workspaces.md) without a person of its own: with all of the folder |
| Put files back with `/rewind` | Yes | No, only the conversation |
| See the names and descriptions of the skills that the session has, also of the host's own ones | Yes | While Remote is on |
| Turn on an MCP server that is off | Yes | No |
| [Switch to Codex or Antigravity](switch-agents.md) and back | Yes | No |
| Turn Remote on or off | Yes | No |

Others write in the sessions that you have opened and turned Remote on for. Their app shows no **+** and no **New session** for your projects, so nobody opens one on your computer by mistake. If they need another session, open it yourself and turn Remote on. This is about the buttons only: commands in a terminal, scheduled tasks and Claude itself can still open one. This holds for every device that is paired with your computer, also for your own phone. A [server without a screen](remote-workspaces.md) has nobody who sits at it, so everybody who is paired can start sessions there.

A session on a machine with an older Owlroom can have a terminal. Everybody has their own view of it: one person can use the chat while another uses the terminal. A terminal has one size, so people who use the terminal view at the same time all get the size of the smallest window.

When several people send at the same moment, the messages go in one after the other. They wait on the computer where Claude runs, up to 20 for a session, and everybody sees [why](claude-sessions.md#while-claude-works). A message that waits for Claude shows who sent it. Your own says **You** when others are there too.

When the connection breaks while your message waits, Owlroom connects again and sends it again, unless it has arrived. Keep the app open until then. After two minutes without a connection the text comes back into the box.

## Look at the files

Everybody who sees a session can look at the files it works on. Open **Files** in the right column, choose a file, and it opens beside the chat. Markdown and web pages are shown as they look; the code button shows the source.

- The files stay on the host's computer. You only read them: what you open is kept in memory, and is gone when you close Owlroom. **Save a copy** puts one on your drive.
- **Open in browser**, above an open file and in the menu of a file, shows it in your own browser. A web page finds its styles, scripts and pictures there, and nothing is written to your drive. The address works on your computer only, while Owlroom runs and the session is shared with you.
- An open file follows the changes that Claude makes, a few seconds later.
- Text files up to 2 MB and pictures up to 8 MB can be opened.
- Turning Remote off for the last session of a project ends this too.

## Remote for several sessions

**Remote** has wider switches too:

- **All sessions here, also new ones**: every session on the same files. You see it when a session has others below it, or is a [lead](lead-sessions.md).
- **All sessions in this project, also new ones**: every session of the project, in all its copies. You can also right-click the project and choose **Remote for all sessions in this project**. The project then has a Remote sign in the sidebar.

Before one of these turns on, Owlroom names the sessions that others will see. Click **Turn on** to agree. Claude in a shared session can also see the names of your other Claude sessions on this computer and write to them.

## Turn it off

Turn the switch off and the others leave at once. The session disappears from their window with everything that they had loaded of it: their Owlroom keeps it in memory only and writes none of it to disk. They see a message that you stopped sharing it, and cannot read on. When no session of a project is shared any more, its files and changes are closed to them, too. You can turn off a single session while its project stays on.

A paired person can still open a terminal on your computer. To end everything, click **Stop sharing** in **Share this machine**: all connections close, and with them the terminals that they opened.

What you turned on or off stays so when Owlroom restarts on the host, also after an update: for a session, for all sessions here and for a whole project. If the computer was shared, it is shared again by itself, and the others connect again.

## Human Team

**Human Team** in the right panel, under **Overview**, lists the people at the computer that runs the session. The host sees everybody who joined. The others see the host and the people in sessions they may open themselves. Each person has their own colour, everywhere in the app.

Who is in the session you have open comes first. From 12 people on, **In this session** and **Elsewhere** have their own headings, and you can search for a name or a role.

The small sign at each person says whether they are there. Point at it to read it:

| Sign | Meaning |
|---|---|
| Green dot | At the computer: Owlroom is open, and the computer is in use. |
| Orange moon | Stepped away: nobody touched the computer for 5 minutes, or the window of Owlroom is closed to the tray. |
| Grey ring | Closed: Owlroom doesn't run there, or its network is gone. |

On Linux, a person counts as stepped away when the window of Owlroom was not in front for 5 minutes. An older Owlroom doesn't say that somebody stepped away. That person is then shown as on.

### Names and emoji

Point at your row in **Human Team** and click the pencil to change your name, your role and the emoji that stands for you instead of your initials. Everybody sees it at once, on every computer you are connected to.

On the host's computer every row has the pencil, so the host can change all names and emoji. The person keeps what the host gave them, also after they connect again, until they change it themselves. When the host leaves the name empty, the person's own name is back.

- Choose one of the emoji, or type another one into the last field.
- Tags and colours stay with the person. What was said before keeps the name from then.
- A computer with an older Owlroom shows a new name after you connect again, and no emoji.

The top of a session also shows who is in it.

Somebody who closes Owlroom, or whose network is gone, stays in the list with the grey ring for seven days. Claude and you can still tag them. They leave at once when they click **Disconnect** or **Forget machine** on their side.

## Tag people

Type `@` in the message box and choose a name to ask somebody something:

> @Mai is this error text correct for new customers?

People come first in the list, before files. Claude can tag people too, in its questions and answers. When two people have the same name, the one who comes later gets a number, such as "Mai 2". So a tag always means one person.

The agent sees `+Mai` instead of `@Mai`: Claude Code reads `@` as a file, so Owlroom sends the name with `+`. In a terminal you can type `+Mai` yourself.

The person who is tagged gets:

- a purple dot on the session;
- a notice at the top right, such as "Mai tagged you in Checkout", for 12 seconds. A click opens the session at the question;
- the sound for **Agent question** from [Notifications](notifications.md).

When another app is in front, or the Owlroom window is closed, the notice comes from the system. On Windows a click on it opens the session. Nothing appears for a session you are looking at.

You don't have to keep the window open. When you close it, Owlroom stays in the system tray for as long as you are connected to another computer, and also while that computer can't be reached. So you hear at any time when Claude or somebody needs you. To quit, use the tray icon.

If Owlroom isn't running, or your computer is off, you get the notice when you are connected again. Owlroom shows the three latest tags you haven't looked at. All of them have a purple dot.

The purple dot goes away when the person opens the session.

Only the person who is tagged gets a sign. For everybody else the session looks as before, and anybody may write the next message.

You can tag only people who are in the Human Team and may open the session. So turn on Remote before you tag somebody on another computer. When Owlroom restarts on the host, tags that nobody has looked at are only in the history.

## What Claude knows about people

While [Remote](#2-turn-on-remote) is on for a session, Claude and Codex are told who did what:

- **Each message** comes with a note: the name and role of the person who sent it, whether they sit at the host's computer or at another one, and when it was sent.
- **Each decision** has one too: who approved a plan, who answered a question, and who answered no in the chat.

So you can ask "who wanted SQLite?" or "who approved this plan?", also later in the conversation. The note stands next to the message, not in it: the chat shows only what was typed. It goes along when the conversation is compacted, when you open the session again, and when you [switch between Claude and Codex](switch-agents.md).

- When Owlroom can't tell who it was, the note says so and names nobody.
- Names and roles are what people call themselves. The note says that to the agent, too. It doesn't know who may decide what: if only one person may, tell it.
- While Remote is off, nothing is added to what you type.
- Antigravity isn't told who wrote a message. After a switch it reads the notes of earlier ones.

Colours, tags and the history are for people only.

## History

**History** at the top of a session lists what people and Claude did, by day and with the newest first: messages, tags, answers to questions, plans that were approved or sent back, permissions, work that was stopped, Remote turned on or off, who joined or left, and sessions that Claude opened. Each entry has the person's name and role at that moment, and the time.

- **All**, **Messages** and **Decisions** choose what you see. Decisions are answers, plans and permissions.
- A tag says who was asked, such as "Claude asked Mai".
- Choose one person to see what they did and what they were asked, or search for a name or for words. Older entries load when you scroll down.
- On the host, a short code such as `a1b2c3d4` stands beside each person from another computer. It belongs to their pairing: two people with the same name have different codes, and somebody who changes their name keeps theirs. Point at it for the whole code, or search for it to see everything that came through this pairing. Whoever pairs again gets a new one. Paired machines don't see the codes, nobody can connect with one, and entries from before this version have none.
- Click an entry to see its place in the chat.
- For a session that opened others, **Include sessions it opened** adds what happened there.
- `Escape` closes the list.

Good to know:

- Nobody can change or remove an entry in the app. The list is on the computer that runs the session. It goes away when you delete the session.
- When Owlroom can't tell who did something, for example because two people pressed `Enter` at the same moment, it says **Unknown**.
- A computer with an older version lists only the messages.

## Limits

- **Remote is not a security boundary.** It hides sessions from paired machines, but a paired machine can still open a terminal on the host. Pair only with people you trust.
- **Accounts.** Everybody in a session uses the Claude account of the host. Read [who may use your account](remote-workspaces.md) first. For a team, sign the host in with an [API key](authentication.md#use-an-api-key) or your company's gateway. Anybody who can type in a session or a terminal there can also read that key.
- **Versions.** Both computers need a version with this feature. Otherwise you see "That machine needs an update".
- **Standalone server.** A [`owlroom-server`](remote-workspaces.md#headless-server-standalone) has no Remote switch. Every paired machine sees every Claude session on it.
