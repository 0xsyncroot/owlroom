# Remote machines

Owlroom can connect to Owlroom on another machine over an encrypted connection. The projects, sessions and terminals of that machine then appear next to your own.

To work with other people in one Claude session, start with [Working together](working-together.md). This page is about the connection itself.

> [!WARNING]
> **Whose account is used**
>
> Agents on another machine use the Claude sign-in of *that* machine. If you pair several devices with a machine that is signed in to your Claude Pro or Max plan, all of them use that one plan.
>
> [Anthropic's Consumer Terms](https://www.anthropic.com/legal/consumer-terms) prohibit making your account "available to anyone else." Pair only your own devices with a machine that uses a Pro or Max plan. To let other people in, sign that machine in with an API key or your company's gateway.

<a id="sharing-from-the-desktop-app"></a>

## Share this machine

Click **Share** at the bottom of the sidebar. The app then accepts connections on port 7683. For paired machines this means:

- They see your projects.
- They see a Claude session only after you turn on [Remote](working-together.md#let-somebody-in) for it.
- They see chats with other agents, such as Codex, as soon as they are connected.
- They get no button for a new session, so nobody opens one on your machine by mistake. They write in the sessions that are there. What Claude does for them runs on your machine, with your models, MCP servers and environment, and you see it in your window too.

The **Share this machine** window shows the connection string. It also shows it as a QR code, for the [mobile app](mobile-app.md):

```
owlroom://work-laptop.local:7683/aBcDeFgH1234...
```

- **Stop sharing** disconnects every paired device. Until you click it, your machine is shared again whenever Owlroom starts, also after an update. If that fails, for example because another program uses the port, Owlroom says so.
- **Reset pairing** makes a new connection string and disconnects every paired device. Each one has to pair again. Use it when a device is lost or somebody else got the string.

## Headless server (standalone)

> [!NOTE]
> **No download yet**
>
> The releases do not have `owlroom-server` yet. Until they do, build it from the [source code of version 0.3.6](https://github.com/0xsyncroot/owlroom/tree/v0.3.6), which is the last open one: `cargo install --path src-server`.

For a machine without a screen, run the server on its own:

```bash
# Start it (generates a TLS certificate and pairing token on first run)
owlroom-server
```

On startup it prints the connection string:

```
owlroom-server vX.Y.Z listening on wss://0.0.0.0:7683
Name: Work Laptop

Connection string (paste into Owlroom):
  owlroom://work-laptop.local:7683/aBcDeFgH1234...
```

The standalone server reads the same database as the desktop app on that machine. Add repositories with the desktop app (or the [`owlroom` CLI](cli-client.md)) on the server machine; connected machines can't add repositories. The server has no Remote switch: **every paired machine sees every Claude session on it**, and anybody who is connected can answer **Trust this folder?**.

At startup the standalone server also captures the user's login-shell environment, so agents and terminals get the same `PATH` and toolchains as an interactive shell.

## Connect to a machine

### On the same network

The other machine appears in the sidebar under **Nearby**. Click **Connect** and enter the pairing token, which is the last part of its connection string. Check **Your name** and **Your role**, then click **Pair**. Before sending the token, Owlroom checks that the server's TLS certificate matches the fingerprint it advertised on the network. If it doesn't match, pairing is refused and the token is never sent.

### With the connection string

Click **Connect** at the bottom of the sidebar and paste the whole connection string. Check **Your name**, which starts as your computer's name, and add **Your role** if you like. People in the same session see them. Then click **Connect**. Owlroom signs in and keeps a session token. The token stays on the Rust side and is never handed to the webview.

### In the sidebar

Each machine is a group with its own header, and each group scrolls by itself. See [What they see in the sidebar](working-together.md#what-they-see-in-the-sidebar).

### Stay connected

- **Auto-connect.** Paired machines connect again each time Owlroom starts. **Disconnect** turns this off for that machine, and **Connect** turns it on again. Disconnect also takes you out of the [Human Team](working-together.md#human-team) there; closing Owlroom does not. Both are on the machine's row and in its right-click menu.
- **Network delay.** A connected machine shows a time such as **24 ms** next to its name. It is how long the network takes to that machine and back, without the time Claude needs. Owlroom measures it when it connects and then every 15 seconds. To see where the time of a message goes, read [How long a message takes](diagnostics.md#how-long-a-message-takes).
- **Large files.** A large file goes over the connection in parts, and messages, terminals and questions go in between. A message in the same session waits for the file that you sent before it, so they arrive in order. Both machines need a version of Owlroom that does this. With an older one on either side, everything else waits until the file is through.
- **Reconnect.** If a connection drops (server restart, sleep, network change), Owlroom shows a toast and keeps retrying in the background. A connection that goes silent without closing is treated as dropped after about 45 seconds. If the connection drops, or a server stops answering a request for 10 minutes, the request fails with an error saying the server may still have completed it; Owlroom never resends it on its own. Retries start after 1 second and back off to every 30 seconds. The machine's header says "Reconnecting…" while a retry is pending; click **Stop reconnecting** on it to end that.
- **Pair again.** Owlroom stops retrying and asks you to pair again when the server no longer accepts this device (its pairing was reset or this device's session was revoked) or when its certificate changes. A certificate can change because the server was reinstalled or its config was reset, but a mismatch can also mean someone is impersonating the server. Pairing again with the server's token updates the saved entry instead of adding a duplicate.
- **Missed updates.** Plan approvals and agent questions raised while you were disconnected appear when you reconnect or open that chat. When you reconnect, or a busy connection falls behind and drops events, Owlroom reloads that server's sessions and each loaded chat, so a turn that finished in the meantime no longer shows as running.
- **Forget machine** in the machine's right-click menu, or the **X** on a machine that isn't connected, revokes this device's session on that server, connecting briefly to do so. If the server can't be reached, the entry is still removed and Owlroom tells you the session is still valid; use **Reset pairing** on that machine to revoke it.

## What works on another machine

| Works | Only on your own computer |
|---|---|
| [Claude sessions](claude-sessions.md) with Remote on: chat, terminal, pictures and files, question cards, History | Changing files in the [file editor](file-editor.md), and file names after `@` |
| [Files of a project](working-together.md#look-at-the-files), to read | SCM / pull-request panel |
| Chat with other agents: send, stop, queue, and history | |
| [Dashboard](dashboard.md): sessions of connected machines | Turning Remote on or off, [lead sessions](lead-sessions.md) and Sleep |
| Sessions: rename, stop, archive, and start on a server without a screen | Attachments for other agents |
| Plan approvals, `AskUserQuestion`, and tool approvals (other agents) | Mid-turn steering (falls back to the queue) |
| Terminals (the shell runs on the remote machine) | Checkpoints, rollback, and forking |
| Diff file list, per-file diffs, and commit diffs | `!` shell commands and repository settings |
| | [Factory](factories.md) boards and controls |
| | Deleting workspaces, and archiving one that has a session with Remote off |

A machine shared with **Share this machine** also serves its factory methods to paired clients, with the same `{code, message}` errors the CLI gets (in the error's `data`), and sends them the `factory-updated` signal. The desktop app does not show another machine's factories.

Terminals you open on another machine belong to this window: nobody else sees them, and they close when the connection ends. They get IDs of their own on your machine, so they never collide with local terminals or with terminals from another server.

## Manage the server

```bash
# Regenerate the pairing token (revokes all existing sessions)
owlroom-server regenerate-token

# Print the current connection string
owlroom-server show-connection-string

# Bind to a specific interface or port
owlroom-server --bind 192.168.1.50 --port 9000

# Disable mDNS advertisement
owlroom-server --no-mdns
```

## Security

All traffic is encrypted with **TLS**. The local app pins the server's certificate fingerprint on first connection (**trust-on-first-use**), similar to SSH's `known_hosts`. This means:

- The first connection requires the pairing token. When pairing from **Nearby**, the certificate is also checked against the fingerprint advertised over mDNS.
- Later connections authenticate with the saved session token, and only if the server presents the pinned certificate.
- If the server's certificate changes, the connection is refused until you pair again.

A paired device has full control of the projects on that machine. It can open terminals, read changes, write in sessions and archive them, and run agents. Treat the connection string like a password. A Claude session without Remote is hidden from paired devices, but a paired device can still open a terminal on your machine. So Remote is not a security boundary.

Only the person at the computer that runs a workspace can delete it. The same goes for archiving a workspace that has a Claude session without Remote, even a closed one. A paired device can't archive a factory together with such workspaces either.
