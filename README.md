<p align="center">
  <img src="assets/logo.png" alt="Owlroom" width="96" />
</p>

<h1 align="center">Owlroom</h1>

<p align="center">Many Claude Code sessions in one place, shared with your team.</p>

<p align="center">
  <a href="https://github.com/0xsyncroot/owlroom/releases/latest"><b>Download</b></a> ·
  <a href="docs/README.md">Guides</a> ·
  <a href="CHANGELOG.md">What changed</a> ·
  <a href="https://github.com/0xsyncroot/owlroom/issues">Report a problem</a>
</p>

Owlroom is a desktop app for Windows, macOS and Linux. It runs many [Claude Code](https://code.claude.com/docs/en/overview) sessions side by side. Each session is the real `claude` program that you installed, shown as a chat or as a terminal. People on other computers can join a session, read along, type, and answer Claude's questions.

It is not an official Anthropic product.

<img src="assets/screenshots/session.png" alt="A session shown as a chat, with the other sessions in the sidebar" />

<p>
  <img src="assets/screenshots/dashboard.png" alt="The dashboard shows which sessions work and which need you" width="49%" />
  <img src="assets/screenshots/question.png" alt="Claude asks a question, with answers to choose from" width="49%" />
</p>

## What it does

- **Real Claude Code.** Your sign-in, model, MCP servers, plugins, hooks and `CLAUDE.md` apply. An internal gateway set through `ANTHROPIC_BASE_URL` works too.
- **Many sessions.** A dot on each session and a dashboard show which ones work, are done, or need you. Put the idle ones to sleep together to free memory.
- **Right in your folder.** A project is a folder, with or without git, like in an editor. Sessions run Claude there. Owlroom makes no copy and no branch.
- **Fork.** Go on from a conversation in a second session and keep the first.
- **Work together.** Turn on Remote for a session, tag people with `@`, and see who asked and decided what.
- **Lead sessions.** One Claude session splits a list of work and opens the sessions it needs.
- **Also included:** changes and a file editor, terminals, pull request status for GitHub, scheduled messages, and other agents such as Codex and Antigravity.

> [!WARNING]
> Sessions open with `--dangerously-skip-permissions` by default, so Claude runs commands without asking. When Remote is on, everyone who joins can make it do so on your computer. Let in only people you would give a terminal. To change the default, set **Settings → Claude → Open Claude with** to **My CLI settings**.

## Install

1. Install [Claude Code](https://code.claude.com/docs/en/setup) and git, and sign in once with `claude`.
2. Download the file for your system from the [Releases page](https://github.com/0xsyncroot/owlroom/releases/latest).
3. **Windows:** extract the zip and open `Owlroom.exe`. There is nothing to install. **Linux and macOS:** install the file as usual.

A new version may come out for Windows first. The newest file for your system is on the [Releases page](https://github.com/0xsyncroot/owlroom/releases) then, a little further down.

The files are not signed, so your system warns when you open them. The notes of each release say what to click. For a Windows computer without WebView2 and without internet, take the zip with `offline` in its name.

The app does not update itself: put the new version in the place of the old one. Your sessions and settings stay. More is in the [install guide](docs/getting-started/installation.md).

## Share a session

1. On the computer that runs the session, click **Share** at the bottom of the sidebar and copy the connection string.
2. Open the session, click **Remote** and turn on **This session**. Nobody sees a session before that.
3. On the other computer, click **Connect** at the bottom of the sidebar, paste the string, and check your name and role.

Traffic is encrypted with TLS, and the certificate is pinned on the first connection. A paired machine can also open terminals on the host and reach its files that way, so treat the string like a password.

## Limits

- **Accounts.** Everyone in a session uses the Claude account of the host. [Anthropic's Consumer Terms](https://www.anthropic.com/legal/consumer-terms) do not let you make your account available to anyone else. To let other people in, sign the host in with an API key or your company's gateway.
- **Names are not checked.** Name and role are what people typed.
- **Pull requests** show for GitHub only. Everything that is plain git works with any server.
- **No signed builds**, and no updates in the app yet.

## Guides

- [Your first session](docs/getting-started/first-workspace.md)
- [Claude sessions](docs/features/claude-sessions.md)
- [Working together](docs/features/working-together.md)
- [Lead sessions](docs/features/lead-sessions.md)
- [Many sessions on small machines](docs/features/many-sessions.md)
- [Settings](docs/features/settings.md)
- [Privacy: which data goes where](docs/privacy.md)

[All guides](docs/README.md)

## Problems and ideas

Open an [issue](https://github.com/0xsyncroot/owlroom/issues). Say your system, the version of Owlroom and what you did. Leave out tokens, connection strings and private code. Report a security problem as [SECURITY.md](SECURITY.md) describes, not in an issue.

## License

Owlroom is made by [0xsyncroot](https://github.com/0xsyncroot). It is free to use, but it is not open source: this repository has the releases, the guides and the issues, and the [license](LICENSE) says what you may do. Versions up to 0.3.6 were open source. Their source code stays under the Apache License 2.0 at their tags, the last one at [v0.3.6](https://github.com/0xsyncroot/owlroom/tree/v0.3.6).

The work of other people in the app is listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Owlroom is an independent project. It is not made, endorsed or supported by Anthropic. "Claude" and "Claude Code" are trademarks of Anthropic, PBC. The app starts the unmodified `claude` program, which signs in by itself.
