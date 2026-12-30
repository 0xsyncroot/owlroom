# Authentication

Owlroom runs the official `claude` CLI you have installed. The CLI signs in to Anthropic; Owlroom does not do it for you. If `claude` works in your terminal, your sessions need nothing more.

## When you are not signed in

Open a session. In place of Claude you see **Sign in to Claude**, with two ways:

- **Claude subscription** opens Claude's own sign-in page in your browser, for a Pro, Max, Team or Enterprise plan. If the browser cannot reach Owlroom, paste the code from the page.
- **API key** takes a key from the [Claude Console](https://platform.claude.com/) or from a gateway, and an optional **Base URL**.

The session starts when you are signed in. For a Console account, your company's sign-in, Bedrock, Vertex or Foundry, choose **Open terminal tab**. For a Console account or your company's sign-in, run `claude auth login` there. For Bedrock, Vertex or Foundry, run `claude`, which asks for what it needs. Owlroom notices when you are signed in and starts the session. A message that you had already sent waits until then.

On a machine that belongs to somebody else, only its owner can sign in.

## Use an API key

Enter the key in a session as above, or in **Settings > Claude** under **Sign in with**. Leave **Base URL** empty for Anthropic. A gateway needs its address, for example `https://gateway.example.com`, and must offer the Anthropic Messages API. When you save, Owlroom sends that address one empty request, which uses no tokens. If it refuses the key, nothing is saved. If it does not answer, the key is saved and Owlroom says that it could not check it.

**Sign in with** chooses between the key and your Claude Code sign-in for new sessions. Both can stay on the machine. A session that runs keeps what it started with. It takes the new choice when you **Restart** it, or when it goes on after a [rest](claude-sessions.md#idle-sessions-rest).

What to know:

- **Cost.** Usage is billed to the key, not to your Claude plan. An API key has no plan limits, so the Usage panel has none to show.
- **Where the key is.** In `claude-sign-in.json` in Owlroom's data folder (`~/.owlroom`), as plain text. On macOS and Linux only your user account can open the file. On Windows it has the rights of your user folder. **Remove key** deletes it. Owlroom shows only the last four characters. Other users of the computer may see the base URL, not the key, in the list of running programs.
- **Who can use it.** Claude Code gets the key from Owlroom through an `apiKeyHelper` in the session's own settings. A command that runs in the session can read it too, like any sign-in of yours. That includes the commands of people you share a session or a terminal with, and the hooks of a project you trust.
- **Where it goes.** Only to the address you saved it for. A session that started with another address does not get it. A session with the key ignores the certificate variables that a project sets in its environment or its Claude settings, and with an `http://` address also its proxy variables. With an `https://` address a project's proxy still applies: it sees the name of the host, not the key. What your own shell sets always applies. A Nix shell can still set its own variables.
- **Claude Code's version.** With a gateway, use Claude Code 2.1.246 or newer. Older versions also send the key to Anthropic with their usage reports.
- **Usage data.** Your conversation goes only to the gateway, but Claude Code still sends usage data to Anthropic. You can [stop it](../privacy.md#stop-the-usage-data).
- **Use `https`.** Over `http://`, others on the network can read the key.
- **What stops.** Claude Code's [Remote Control](claude-remote-control.md) and its voice input do not work with an API key.
- **Changed or removed key.** An open session stops working within about five minutes after you remove the key or change its address, and says so. Restart it.

A sign-in that belongs to a project wins over the key: an [extra Claude account](claude-accounts.md), a key, token or gateway in the project's environment or `.claude/settings.json`, or a `CLAUDE_CONFIG_DIR` of its own. So do an organization's managed settings files that set a key or a gateway. Owlroom cannot see settings that an organization sends in another way. If those name another address, the session does not get the key and says so. If they allow only one sign-in method (`forceLoginMethod`), Claude Code refuses the key and says why in the session. Claude Code before 2.1.290 can ask once more about the key.

## Where Owlroom does and doesn't touch your credentials

For agent traffic — the bulk of what Owlroom does — credentials are off-limits:

- Owlroom does **not** read or forward your Claude OAuth tokens to spawned agent subprocesses.
- Without an API key saved in Owlroom, a [Claude session](claude-sessions.md) gets the sign-in variables of your own environment unchanged (`ANTHROPIC_BASE_URL`, `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_API_KEY`, `CLAUDE_CODE_OAUTH_TOKEN` and the Bedrock and Foundry keys), so an internal gateway works as it does in your terminal. When the session uses an [extra Claude account](claude-accounts.md), inherited sign-in variables are left out so that account is the one used.
- Your Claude Code credentials live where the official CLI puts them: macOS Keychain entry **`Claude Code-credentials`**, or `~/.claude/.credentials.json` on Linux.
- [Extra Claude accounts](claude-accounts.md) each sign in with the same CLI inside their own config directory, so their logins are stored separately by Claude Code and are never read by Owlroom.

There is one exception: the **Usage panel**. To surface your subscription type, rate-limit tier, and current consumption, Owlroom reads the OAuth tokens from the keychain / credentials file and calls Anthropic's usage API directly. It never refreshes or rewrites them: when the stored access token has expired, the Usage panel says so and updates after the CLI renews it. Tokens never leave the local process boundary except as the standard `Authorization` header on those requests. This runs when you open the Usage panel or when a usage meter in the app refreshes.

If you sign in or out of Claude Code outside Owlroom, Owlroom picks it up automatically the next time it spawns an agent (and the next time the Usage panel refreshes).

## Signing in from inside Owlroom

The **Settings > Claude > Claude Code** row checks `claude auth status --json` with the same resolved Claude binary and sanitized subprocess environment used for agent runs, then triggers `claude auth login` from inside Owlroom when you need to sign in again. In a Claude session, `/login` opens this place in the settings. With other agents, `/login` starts the sign-in for the current provider; for Codex it runs `codex login`. The row's refresh button performs a small authenticated Claude CLI request, so it can catch a revoked token that still exists locally. Chat auth failures route you to that row and carry the latest failure message with them, so a revoked token or 401 stays visible even if the CLI still has local credentials. Usage panel credential failures reuse the same sign-in flow. You can also run `claude auth login` in any terminal; a session that waits for a sign-in starts when you come back to Owlroom.

When Owlroom triggers the Claude Code sign-in flow, the CLI:

1. Starts a localhost HTTP listener.
2. Opens your browser to the OAuth URL.
3. Captures the authorization code via the local callback, or asks you to paste the browser code into Owlroom when Claude Code prompts for manual entry.
4. Writes the resulting credentials to the keychain (or `.credentials.json` on Linux).

Two events stream from the Tauri backend to the Claude Code sign-in panel while this runs:

- `auth://login-progress` — one entry per line of stdout/stderr from the CLI subprocess.
- `auth://login-complete` — fired once when the process exits, indicating success or the error message.

Cancel via the in-panel cancel button (kills the subprocess) or by closing the browser tab; the panel surfaces the error and you can retry.

## Pro and Max plans (OAuth)

If you've authenticated `claude` with a Pro or Max subscription, Owlroom's spawned agents use that authentication. Token usage shows up under your Anthropic account at [claude.ai/settings/usage](https://claude.ai/settings/usage), and the Usage panel inside Owlroom can deep-link there.

### Parallel agents and your plan

Per the [Claude Code legal and compliance page](https://code.claude.com/docs/en/legal-and-compliance):

> Advertised usage limits for Pro and Max plans assume ordinary, individual usage of Claude Code and the Agent SDK.

Owlroom can run multiple agents in parallel git worktrees. **We recommend keeping default parallelism low (1–3 simultaneous agents)** and treating heavier use as something you explicitly opt into. Whether running N parallel agents counts as "ordinary, individual usage" under your plan is a judgment Anthropic reserves for itself; Owlroom is the affordance, but the responsibility for staying within your plan's terms is yours.

If you need higher throughput, the supported path is an [API key](#use-an-api-key) from the [Claude Console](https://platform.claude.com/), which is governed by Anthropic's [Commercial Terms](https://www.anthropic.com/legal/commercial-terms).

## Plugin secrets

Claude Code plugins may require their own secrets (API keys, OAuth tokens for third-party services, etc.). Owlroom stores these in the same secure-storage object Claude Code itself uses — the macOS Keychain entry `Claude Code-credentials` or `~/.claude/.credentials.json` on Linux — but only under its own `pluginSecrets` namespace.

Your Claude OAuth tokens (`claudeAiOauth.*`) are never read or written by Owlroom's plugin code. The two namespaces are isolated by key prefix.

## Agent providers

Owlroom supports running an agent against [agent providers](providers.md) (Ollama, OpenAI, Codex) via **Settings > Agents and providers**. Each provider has its own credential expectations — see the per-provider docs. The Anthropic Pro/Max OAuth flow described above only applies when the active provider is the official `claude` CLI.

## Signing out

To sign out of your subscription, run `claude auth logout` in a terminal. The next session you open asks you to sign in again. An API key stays until you click **Remove key** in **Settings > Claude**.

## See also

- [Usage & Metrics](usage-and-metrics.md) — viewing your token consumption and quota
- [Privacy](../privacy.md) — what Owlroom stores locally and what flows over the network
