<p align="center">
  <img src="assets/logo.png" alt="Coclaude" width="96" />
</p>

<h1 align="center">Coclaude</h1>

<p align="center">Manage many Claude Code sessions in one place, and work in them with your team.</p>

Coclaude is a desktop app for Windows, macOS and Linux that runs many [Claude Code](https://code.claude.com/docs/en/overview) sessions side by side. Each session is the real `claude` CLI that you installed, shown as a chat or as a terminal. People on other computers can join a session, read along, type and answer Claude's questions.

## What it does

- **Real Claude Code.** Opening a session is the same as typing `claude` in that folder. Your sign-in, model, MCP servers, plugins, hooks and `CLAUDE.md` apply. An internal gateway set through `ANTHROPIC_BASE_URL` works too.
- **Many sessions.** A dot on each session and a dashboard show which ones work, are done or need you. Put the idle ones to sleep together to free memory.
- **Right in your folder.** A project is a folder, with or without git, like in an editor. Sessions run Claude there. Coclaude makes no copy or branch and changes nothing in it.
- **Fork.** Go on from a conversation in a second session and keep the first.
- **Work together.** Turn on Remote for a session, tag people with `@`, and see who asked and decided what.
- **Lead sessions.** One Claude session splits a list of work and opens the sessions it needs.
- **Also included:** changes and file editor, terminals, pull request status for GitHub, scheduled messages, and other agents such as Codex.

> [!WARNING]
> Sessions open with `--dangerously-skip-permissions` by default, so Claude runs commands without asking. When Remote is on, everyone who joins can make it do so on your computer. Let in only people you would give a terminal. To change the default, set **Settings → Claude → Open Claude with** to **My CLI settings**.

## Build and install

There are no prebuilt downloads yet; build it from source.

You need [Claude Code](https://code.claude.com/docs/en/setup), git, [Rust](https://rustup.rs/), [Bun](https://bun.sh/), the [Tauri system packages](https://tauri.app/start/prerequisites/) and the Tauri CLI (`cargo install tauri-cli --version "^2" --locked`).

- **Windows 10 or 11:** the Visual Studio C++ Build Tools and the WebView2 runtime. WebView2 is part of Windows 11 and of most Windows 10 systems; on Windows 10 LTSC you must install it. Run the commands in Git Bash.
- **Debian or Ubuntu:** also install `libasound2-dev`.

```sh
git clone https://github.com/0xsyncroot/co-claude.git
cd co-claude
make setup
make build
```

The program is in `target/release`, the installers in `target/release/bundle`. Without `make`, see [the install guide](site/src/content/docs/getting-started/installation.mdx).

To run it from source during development, use `make dev`, or `.\scripts\dev.ps1` on Windows.

## Work together

1. On the computer that runs the session, click **Share this machine** and copy the connection string.
2. On the other computer, click **Add remote machine**, paste it, and check your name and role. The name starts as the computer's name.
3. On the first computer, open the session, click **Remote** and turn on **This session**. Nobody sees a session before that.

Traffic is encrypted with TLS, and the certificate is pinned on the first connection. A paired machine can also open terminals and files on the host, so pair only with people you trust. Names and roles are what people typed; they are not verified.

For a machine without a screen, run the server on its own:

```sh
cargo install --path src-server
claudette-server
```

## Documentation

The guides are in [`site/src/content/docs`](site/src/content/docs). Good starting points:

- [Your first session](site/src/content/docs/getting-started/first-workspace.mdx)
- [Claude sessions](site/src/content/docs/features/claude-sessions.mdx)
- [Working together](site/src/content/docs/features/working-together.mdx)
- [Lead sessions](site/src/content/docs/features/lead-sessions.mdx)
- [Many sessions on small machines](site/src/content/docs/features/many-sessions.mdx)
- [Settings](site/src/content/docs/features/settings.mdx)
- [Command line](site/src/content/docs/features/cli-client.mdx)

Some technical names still say `claudette`: the CLI, the server, the data folder and `claudette://` links. They stay so that existing data and paired machines keep working.

## Development

```sh
make check         # format, lint, types and tests
make check-tauri   # the same for the desktop app
```

The architecture and the rules for changes are in [AGENTS.md](AGENTS.md).

## Credits and license

Coclaude is based on [Claudette](https://github.com/utensils/Claudette) by Utensils. Both are under the [MIT License](LICENSE).

Coclaude is an independent project. It is not affiliated with or endorsed by Anthropic. "Claude" and "Claude Code" are trademarks of Anthropic, PBC. The app starts the official `claude` CLI, which signs in by itself. Each person should use their own account; for a team, use an API key or your own gateway.
