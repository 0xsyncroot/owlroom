<p align="center">
  <img src="assets/logo.png" alt="Owlroom" width="96" />
</p>

<h1 align="center">Owlroom</h1>

<p align="center">Many Claude Code sessions in one place, shared with your team.</p>

Owlroom is a desktop app for Windows, macOS and Linux. It runs many [Claude Code](https://code.claude.com/docs/en/overview) sessions side by side. Each session is the real `claude` command that you installed, shown as a chat or as a terminal. People on other computers can join a session, read along, type, and answer Claude's questions.

It is not an official Anthropic product. It is based on [Claudette](https://github.com/utensils/Claudette) by Utensils.

<img src="assets/screenshots/session.png" alt="A session shown as a chat, with the other sessions in the sidebar" />

<p>
  <img src="assets/screenshots/dashboard.png" alt="The dashboard shows which sessions work and which need you" width="49%" />
  <img src="assets/screenshots/question.png" alt="Claude asks a question, with answers to choose from" width="49%" />
</p>

## What it does

- **Real Claude Code.** Opening a session is the same as typing `claude` in that folder. Your sign-in, model, MCP servers, plugins, hooks and `CLAUDE.md` apply. An internal gateway set through `ANTHROPIC_BASE_URL` works too.
- **Many sessions.** A dot on each session and a dashboard show which ones work, are done, or need you. Put the idle ones to sleep together to free memory.
- **Right in your folder.** A project is a folder, with or without git, like in an editor. Sessions run Claude there. Owlroom makes no copy and no branch.
- **Fork.** Go on from a conversation in a second session and keep the first.
- **Work together.** Turn on Remote for a session, tag people with `@`, and see who asked and decided what.
- **Lead sessions.** One Claude session splits a list of work and opens the sessions it needs.
- **Also included:** changes and a file editor, terminals, pull request status for GitHub, scheduled messages, and other agents such as Codex.

> [!WARNING]
> Sessions open with `--dangerously-skip-permissions` by default, so Claude runs commands without asking. When Remote is on, everyone who joins can make it do so on your computer. Let in only people you would give a terminal. To change the default, set **Settings → Claude → Open Claude with** to **My CLI settings**.

## Build and install

Download the file for Windows, Linux or macOS from the [Releases page](https://github.com/0xsyncroot/owlroom/releases). The files are not signed, so your system warns when you open them; the release notes say what to click. On Windows there is nothing to install: extract the zip and open `Owlroom.exe`. For a computer without WebView2 and without internet, take the zip with `offline` in its name. The app does not update itself: put the new version in the place of the old one.

You can also build it from source.

You need:

- [Claude Code](https://code.claude.com/docs/en/setup), installed and signed in, and git
- [Bun](https://bun.sh/)
- [Rust](https://rustup.rs/) **1.99.1**. Rust 1.100 and newer cannot build the app yet.
- the Tauri command line: `cargo install tauri-cli --version "^2" --locked`
- what your system needs:

| System | Install first |
|---|---|
| Windows 10 or 11 | Visual Studio C++ Build Tools and [WebView2](https://developer.microsoft.com/en-us/microsoft-edge/webview2/). Windows 11 and most Windows 10 systems have WebView2; Windows 10 LTSC does not. Run the commands below in Git Bash. |
| Debian or Ubuntu | `sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev` |
| macOS | `xcode-select --install` |

Then:

```sh
git clone https://github.com/0xsyncroot/owlroom.git
cd owlroom
rustup override set 1.99.1
make setup
make build
```

The program is in `target/release`. On Linux and macOS the installers are in `target/release/bundle`. The first build takes a while. Your build is not signed, so Windows and macOS may warn when you open it. The [install guide](site/src/content/docs/getting-started/installation.mdx) has the commands without `make`, and help for other systems.

## Share a session

1. On the computer that runs the session, click **Share this machine** and copy the connection string.
2. Open the session, click **Remote** and turn on **This session**. Nobody sees a session before that.
3. On the other computer, click **Add remote machine**, paste the string, and check your name and role.

Traffic is encrypted with TLS, and the certificate is pinned on the first connection. A paired machine can also open terminals on the host and reach its files that way, so treat the string like a password.

For a machine without a screen, run the server on its own:

```sh
cargo install --path src-server
owlroom-server
```

## Limits

- **Accounts.** Everyone in a session uses the Claude account of the host. [Anthropic's Consumer Terms](https://www.anthropic.com/legal/consumer-terms) do not let you make your account available to anyone else. To let other people in, sign the host in with an API key or your company's gateway.
- **Names are not checked.** Name and role are what people typed.
- **Pull requests** show for GitHub only. Everything that is plain git works with any server.
- **No signed builds**, and no updates in the app yet.
- **Mobile.** The iOS and Android client in [`src-mobile`](src-mobile/README.md) is early work.

## Documentation

The guides are in [`site/src/content/docs`](site/src/content/docs). Good starting points:

- [Your first session](site/src/content/docs/getting-started/first-workspace.mdx)
- [Claude sessions](site/src/content/docs/features/claude-sessions.mdx)
- [Working together](site/src/content/docs/features/working-together.mdx)
- [Lead sessions](site/src/content/docs/features/lead-sessions.mdx)
- [Many sessions on small machines](site/src/content/docs/features/many-sessions.mdx)
- [Settings](site/src/content/docs/features/settings.mdx)
- [Command line](site/src/content/docs/features/cli-client.mdx)
- [Privacy](site/src/content/docs/privacy.mdx)

What changed is in the [changelog](CHANGELOG.md).

Before 0.0.1 the app was called Coclaude. If you built it then, your sessions and settings are still there: see [Update](site/src/content/docs/getting-started/installation.mdx#update).

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) says how to build, check and send a change. Report security problems as [SECURITY.md](SECURITY.md) describes, not in a public issue.

## Author and license

Owlroom is made by [0xsyncroot](https://github.com/0xsyncroot). It is based on [Claudette](https://github.com/utensils/Claudette) 0.30.0 by [Utensils](https://github.com/utensils), and much of the code is theirs.

Both are under the [MIT License](LICENSE). Libraries, fonts and icons from others are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Owlroom is an independent project. It is not made, endorsed or supported by Anthropic. "Claude" and "Claude Code" are trademarks of Anthropic, PBC. The app starts the unmodified `claude` command, which signs in by itself.
