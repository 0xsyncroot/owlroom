# Privacy

**Nothing you do in Owlroom goes to the people who make it.** The agents it runs do send data, because their models run elsewhere: Claude Code to Anthropic or to your own gateway, Codex to OpenAI, Antigravity to Google. This page says what goes where, and what you can switch off.

## No accounts

Owlroom has no user registration, no login, and no accounts. You build the app and start using it. There is nothing to sign up for.

## Relationship to Anthropic

Owlroom is an independent, community-built tool. It is **not affiliated with, endorsed by, or sponsored by Anthropic, PBC.** "Claude" and "Claude Code" are trademarks of Anthropic, PBC; their use here is descriptive — Owlroom orchestrates the official Claude Code CLI — and does not imply any partnership.

Owlroom does not authenticate to Anthropic on your behalf. It spawns the official `claude` CLI you have installed locally as a subprocess; the CLI authenticates itself with whatever credentials you have configured. For agent runs, Owlroom never reads, copies or forwards your Claude OAuth tokens. The Usage panel does read your login, to ask Anthropic for your limits; see [Authentication](features/authentication.md).

Per the [Claude Code legal and compliance page](https://code.claude.com/docs/en/legal-and-compliance), "advertised usage limits for Pro and Max plans assume ordinary, individual usage of Claude Code and the Agent SDK." We recommend keeping default parallelism low (1–3 simultaneous agents) and treating heavier use as something you explicitly opt into. Responsibility for staying within your plan's terms is yours.

## No remote servers

Owlroom does not operate any remote servers. Nothing you do in Owlroom is transmitted to any servers managed by the people who make Owlroom. There is:

- No telemetry
- No analytics
- No crash reporting
- No usage tracking
- No session recording

## Which data goes where

| Data | Goes to |
|---|---|
| Your conversation with Claude: what you write, and the files and command output that Claude reads | Anthropic. With a [base URL](features/authentication.md) of your own, only that gateway |
| Your conversation with Codex or Antigravity | OpenAI or Google |
| Your conversation with an agent on another provider | That provider |
| What an agent passes to an MCP server, a connector or a website | That server or website |
| How Claude Code is used, and its own errors | Anthropic, [also with your own gateway](#what-claude-code-sends-by-itself). You can [stop it](#stop-the-usage-data) |
| A session with Remote on | The machines you paired, see [Remote machines](#remote-machines) |
| Everything else: your projects, settings and history | Nowhere. They stay [on your machine](#local-storage) |

The programs send these themselves, straight from your machine. No server of ours is in between. What the receiver does with a conversation is in their terms, such as [Anthropic's privacy policy](https://www.anthropic.com/privacy) and your own agreement with them.

### What Claude Code sends by itself

A base URL changes where the conversation goes, and nothing else. Claude Code still talks to Anthropic and a few other addresses:

| What | Address | How to stop it |
|---|---|---|
| Usage events: which commands and features were used, sizes, times and errors, with a number for your device and the session, the model and your system | `api.anthropic.com`, and `http-intake.logs.us5.datadoghq.com` according to Anthropic | The switch below |
| Reports about Claude Code's own errors. Only with a Claude subscription and without a gateway | `browser-intake-us5-datadoghq.com` | The switch below |
| The question which new features are on for you, with the number of your device, your plan and the host name of your gateway | `api.anthropic.com` | The switch below |
| Whether fast mode is available, and a list of known connectors | `api.anthropic.com` | [Stop more](#stop-more) |
| Release notes and new versions of Claude Code | `raw.githubusercontent.com`, `downloads.claude.ai` | [Stop more](#stop-more) |
| Anthropic's list of plugins | `downloads.claude.ai`, `github.com` | `CLAUDE_CODE_DISABLE_OFFICIAL_MARKETPLACE_AUTOINSTALL=1` |
| Your account, when you are signed in with a subscription | `api.anthropic.com` | Use an API key |
| The host name of each web page that Claude opens, to check it against a block list. Not the rest of the address | `api.anthropic.com` | `"skipWebFetchPreflight": true` in Claude Code's settings |
| Your conversation, with code, when you send it with `/feedback` | Anthropic | Don't send it, or set `DISABLE_FEEDBACK_COMMAND=1` |

Anthropic says that the usage events [never include your code, prompts or file paths](https://code.claude.com/docs/en/data-usage#telemetry-services). We read what Claude Code 2.1.358 sent during one short session on Linux with a gateway of its own. The prompt went only to the gateway. Neither the prompt nor the name of the project's folder was in anything else. Other versions may differ. Anthropic keeps [the full list of addresses](https://code.claude.com/docs/en/network-config#network-access-requirements).

### Stop the usage data

Turn off **Settings → Claude → Send usage data to Anthropic**. Owlroom then starts Claude Code with `DISABLE_TELEMETRY=1` and `DISABLE_ERROR_REPORTING=1`. In the session described above, the usage events and the question about features were gone after that.

- It counts for every Claude Code that Owlroom starts: sessions, scheduled tasks, factories and the sign-in. A session that is open already keeps what it began with.
- It does not count for a `claude` that you type into a terminal yourself. For that, set the two variables in your shell, or under `env` in Claude Code's `settings.json`.
- On a paired machine, the setting of that machine counts.
- The switch is on at first, as in Claude Code itself. Variables that you have set yourself stay.

Claude Code then no longer learns from Anthropic which features are on for you, and [a few are missing](https://code.claude.com/docs/en/env-vars#features-that-need-feature-flag-fetching), such as `/ultrareview`, `/ship` and `/import`. With an older Claude Code, more can be missing: its own Remote Control before 2.1.283, artifacts before 2.1.334, and the skills and plugins of your claude.ai account before 2.1.341. **Remote** in Owlroom is something else and keeps working.

### Stop more

`CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` stops the usage data and also the fast mode check, the connector list, the release notes and the search for new versions. Put it into `~/.claude/settings.json`:

```json
{
  "env": { "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1" }
}
```

Claude Code then **no longer updates itself**, so you have to do that. Its own Remote Control and artifacts are off, and fast mode can be. That is why Owlroom's switch does not set it. In our session, only the account and the list of plugins were still asked for.

### Codex and Antigravity

Owlroom's switch is only for Claude Code. The other two have their own:

- **Codex** sends usage numbers to `ab.chatgpt.com`. To stop them, put this at the end of `~/.codex/config.toml`:

  ```toml
  [analytics]
  enabled = false
  ```

  With Codex 0.180 they were gone after that. It still asks `chatgpt.com` about your account, models, plugins and features, and GitHub about new versions. OpenAI does not say in its documentation what the numbers contain.
- **Antigravity** has **Enable Telemetry** in its `/config` panel. According to [Google](https://www.antigravity.google/docs/settings) it is saved with your account, and always off for business accounts. We have not measured what Antigravity sends.

## Network activity

Besides what the agents send, Owlroom itself reaches a small number of external addresses. None of these handle your prompts or code. Only the last two handle a Claude credential, and only to use it where it belongs.

| Destination | What it's for | When |
|---|---|---|
| `raw.githubusercontent.com/utensils/claudette-community/` | [Community registry](features/community-registry-trust.md), run by the Claudette project | When you open the Community settings or install from them |
| `codeload.github.com/utensils/claudette-community/` | Community themes, plugins and languages | When you install one |
| `peonping.github.io/registry/` | Soundpack registry index | If you open the soundpack picker |
| `github.com/<repo>/archive/refs/tags/<tag>.tar.gz` | Soundpack downloads | Only when you install a pack |
| `huggingface.co/distil-whisper/distil-large-v3/...` | Local speech-to-text model | Only the first time you use voice input |
| `openrouter.ai/api/v1/credits` | OpenRouter credit balance for the usage meter | While an OpenRouter-backed session is active |
| `api.anthropic.com/api/oauth/usage` | Claude subscription limits for the Usage panel and composer meter, using your Claude Code login | When you open the Usage panel or the dashboard, or a usage meter in the app refreshes; cached 5 min |
| `api.anthropic.com/v1/messages`, or your gateway | Checks an [API key](features/authentication.md) with one empty request | When you save a key |

Owlroom's fonts (Inter, JetBrains Mono and Silkscreen) ship inside the app, so the interface loads no fonts over the network.

Owlroom does not check for updates. When it starts, it looks for other Owlroom machines on your local network (mDNS), to fill the **Nearby** list.

There is no telemetry endpoint, no analytics endpoint, and no crash-reporting endpoint. The destinations above exist to make features work, not to track you.

## Local storage

Owlroom stores workspace metadata and chat history in a local **SQLite database** on your machine:

- **macOS**: `~/Library/Application Support/owlroom/owlroom.db`
- **Linux**: `~/.local/share/owlroom/owlroom.db`
- **Windows**: `%APPDATA%\owlroom\owlroom.db`

If you used the app when it was called Coclaude, the folder and the file are still [called `claudette`](getting-started/installation.md#from-coclaude-or-claudette).

This database contains workspace names, chat messages and settings. The conversations of Claude sessions are stored by the `claude` CLI itself, under `~/.claude/`. For the session's [History](features/working-together.md#history), Owlroom also keeps the messages sent to Claude and what people decided and did in the session, with the person's name, role and the time. For a session with Remote on they stay on the host. You can back it up, delete it, or move it at any time.

## Plugin secrets

Claude Code plugins may require their own secrets — API keys, tokens, etc. Owlroom stores these in the same secure-storage object Claude Code itself uses (the macOS Keychain entry `Claude Code-credentials`, or `~/.claude/.credentials.json` on Linux), but only under its own `pluginSecrets` namespace. Your Claude OAuth tokens (`claudeAiOauth.*`) are never read or written by Owlroom's plugin code.

## Remote machines

The optional [connection to other machines](features/remote-workspaces.md) connects your machines directly to each other. Nothing goes through a server of ours. The connection is:

- **End-to-end encrypted** with TLS
- **Authenticated** with trust-on-first-use certificate pinning
- **Your machines only** — a desktop app with **Share this machine** on, or `owlroom-server` that you run yourself. **Share this machine** stays on when you restart the app, until you click **Stop sharing**

When you turn on [Remote](features/working-together.md) for a session, paired machines can read its whole conversation, and see the name and role that each person typed. Names and roles go to connected machines. They also go to Claude or Codex, and so to Anthropic or OpenAI: while Remote is on, [each message and decision](features/working-together.md#what-claude-knows-about-people) comes with a note about who it was from and when. The notes stay in the agent's own record of the conversation on the host. Which pairing each message and decision came through is kept on the host as well, shown only there, and sent to nobody. While Remote is off, Owlroom adds nothing to what you type.

## Source code

Owlroom is not open source any more. Versions up to 0.3.6 were, and [their code](https://github.com/0xsyncroot/owlroom/tree/v0.3.6) stays public under the Apache License 2.0. For newer versions you can't read in the code what this page says. You can check it with a program that shows the connections of the app.
