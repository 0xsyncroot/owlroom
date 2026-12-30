# Agent providers

By default Owlroom opens the official `claude` CLI with your own sign-in. In **Settings > Agents and providers**, you can also point agents at:

- **[Ollama](providers/ollama.md)** — local LLMs running on your own machine, talking Claude's wire format directly.
- **[OpenAI](providers/openai-codex.md#openai-api)** — `gpt-*` models via the OpenAI API gateway, or any vendor's models through an [OpenAI-compatible endpoint](providers/openai-codex.md#openai-compatible-endpoints).
- **[Codex](providers/openai-codex.md#codex)** — ChatGPT subscription-backed Codex through the native `codex app-server` harness.
- **[Antigravity](providers/antigravity.md)** — Google Antigravity models (Gemini and partner models) through the native `agy acp` (Agent Client Protocol) harness.

On startup Owlroom quietly checks for local providers. If it finds the Codex CLI, the Antigravity CLI (`agy`), or an Ollama daemon on `localhost:11434`, that provider is auto-enabled and its model list is refreshed. Turning a local provider off in Settings records an opt-out, so Owlroom will not re-enable it on the next launch. OpenAI API stays manual because it requires an API key and a remote account.

Self-hosted and proxied endpoints are covered by the **API endpoints** card: the built-in endpoint accepts any base URL, and you can [add more](providers/openai-codex.md#several-endpoints) as tabs in the same card, each with its own key and models. The data model also defines `CustomAnthropic` and `CustomOpenAi` kinds, which Settings does not expose.

Some Claude-specific features only have clean equivalents on particular backends. Owlroom hides or disables unsupported controls instead of sending ignored settings.

> [!NOTE]
> **Claude Code or another agent**
>
> Claude Code, Ollama and the OpenAI API all run through the `claude` CLI, so they open as a [Claude session](claude-sessions.md). Codex and Antigravity use Owlroom's own chat, with its controls in the chat header.

## Enabling providers

1. Open **Settings > Agents and providers**.
2. Keep **Agent providers** on to show Ollama, OpenAI API, and custom providers.
3. Keep **Codex** on to show Codex and seed Codex models into the picker.
4. Keep **Antigravity** on to show Antigravity and its models in the picker.
5. Configure each provider you want to use (URL, secret, models).
6. Pick a default in **Settings > Agents and providers > Default agent and model**, or override it for one session from the chat header (agents other than Claude).

When every provider gate is off, the built-in `Anthropic` harness remains exposed. Ollama, OpenAI API, custom backends, native Codex, and Antigravity stay hidden behind their respective gates. Codex and Antigravity do not depend on **Agent providers**: each has its own switch, which turns on when its CLI is detected at startup.

## At a glance

| Provider | Kind | Default base URL | Auth | Setup |
|---|---|---|---|---|
| Claude Code | `Anthropic` | (uses `claude` CLI) | Inherits from Claude Code | [Authentication](authentication.md) |
| Ollama | `Ollama` | `http://localhost:11434` | None (or optional bearer token) | [Ollama](providers/ollama.md) |
| OpenAI API | `OpenAiApi` | `https://api.openai.com` | API key (required) | [OpenAI & Codex](providers/openai-codex.md) |
| Codex | `CodexNative` | (uses `codex app-server`) | `codex login` (managed by `codex` CLI) | [OpenAI & Codex](providers/openai-codex.md) |
| Antigravity | `Antigravity` | (uses `agy acp`) | `agy acp --login` (managed by `agy` CLI) | [Antigravity](providers/antigravity.md) |

## Two execution paths: direct vs gateway

Owlroom splits providers into two architectural categories:

**Direct Claude wire format** (`Anthropic`, `Ollama`, `CustomAnthropic`) — speak Claude's wire format natively *and* return errors with HTTP status codes the Anthropic SDK already classifies correctly. The spawned `claude` CLI just gets a different base URL and auth token; there is no in-process translation layer.

**Gateway** (`OpenAiApi`, `CustomOpenAi`, plus the legacy internal CodexSubscription path) — Owlroom spawns a tiny in-process HTTP listener that the spawned `claude` process is pointed at instead of `api.anthropic.com`. The gateway does full Anthropic ↔ OpenAI `/v1/responses` translation in both directions, since these backends don't speak Anthropic.

**Native harnesses** (`CodexNative`, `Antigravity`) — Owlroom speaks to a purpose-built subprocess instead of spawning `claude`. Codex uses `codex app-server --listen stdio://`, and Antigravity uses `agy acp` (Agent Client Protocol JSON-RPC 2.0 over stdio).

> **Heads up if you configure a custom OpenAI endpoint**: the gateway posts to `/v1/responses`, not `/v1/chat/completions`. An endpoint that exposes Anthropic's `/v1/messages` instead skips the gateway entirely: the OpenAI API card [detects it](providers/openai-codex.md#protocol) and lets Claude Code talk to it directly. Providers that only implement Chat Completions won't work.

## Capability matrix

Providers support different things (`AgentBackendCapabilities` in `src/agent_backend.rs`). The chat header hides what Codex or Antigravity does not support. For the others, you change these inside the `claude` CLI:

| Capability | Anthropic | Ollama | Gateway OpenAI | Codex | Antigravity |
|---|---|---|---|---|---|
| Extended thinking | ✅ | ✅ (when model supports) | ❌ | ✅ (reasoning summaries) | ✅ (thought chunks) |
| Reasoning / effort levels | ✅ (Claude effort) | ❌ | ❌ | ✅ (Codex intelligence) | ✅ (Low / Medium / High / Extra High) |
| Fast mode | ✅ | ❌ | ❌ | ✅ | ❌ |
| 1M-context auto-upgrade | ✅ | ❌ | ❌ | ❌ | ❌ (1M native window) |
| Tool use | ✅ | ✅ | ✅ | ✅ | ✅ |
| Vision | ✅ | ✅ | ✅ | ❌ | ✅ |

Codex exposes fast mode and Codex intelligence through Codex app-server settings. Switching a chat to another provider hides or renames the controls that don't apply.

## How the gateway runtime works

For gateway providers, Owlroom spins up an HTTP listener on `127.0.0.1:0` (random port) per provider and per model. It mints a random auth token for that listener, then exports three env vars into the spawned `claude` subprocess:

- `ANTHROPIC_BASE_URL` — the local gateway URL.
- `ANTHROPIC_AUTH_TOKEN` — the auth token. Cached for the gateway server's lifetime (keyed by backend id + runtime hash) and reused across turns; rotates only when the gateway restarts (e.g., after config or model changes).
- `CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY=1` — tells the CLI to query the gateway for available models.

The gateway translates Claude's request into the OpenAI Responses API (`POST /v1/responses` for OpenAI; `POST /codex/responses` for the legacy Codex subscription path — the unversioned form is intentional, since the upstream Codex Responses endpoint lives directly under `https://chatgpt.com/backend-api/codex/responses` with no `/v1/` segment) and translates the streaming response back. It's an in-process tokio task; no external service.

If the provider config or model changes, the gateway restarts on the next agent turn. There's no manual lifecycle to manage.

## Model selection

The model picker in the chat header is scoped to the active provider. Switching the provider resets the model to that provider's default.

Per-session model selection is persisted in `app_settings` as `model:<session_id>` and `model_provider:<session_id>`. Disabling Agent providers triggers a cleanup pass: only sessions whose persisted model or provider was actually pointing at a non-Anthropic backend (or a non-built-in Claude model) get rewritten to the defaults `anthropic` / `opus` — sessions already on a built-in Claude model are left alone. The cleanup writes new values rather than deleting keys, and resets the live agent on rewritten sessions so the next turn starts fresh against Claude.

## When to choose what

- **Default Claude Code (`anthropic`)** — the default. Keep this unless you have a specific reason to switch.
- **[Ollama](providers/ollama.md)** — air-gapped work, privacy-sensitive code, or offline travel. Quality varies wildly by model.
- **[OpenAI API](providers/openai-codex.md#openai-api)** — if you specifically want `gpt-*` or OpenAI reasoning models, or have prepaid OpenAI credit you'd rather burn than your Claude quota.
- **[Codex](providers/openai-codex.md#codex)** — if you're already paying for ChatGPT Plus/Pro/Team and want to reuse that quota through the native Codex CLI.
- **[Antigravity](providers/antigravity.md)** — if you have Google Antigravity (`agy`) installed and want native ACP access to Gemini and partner models with MCP, vision, and live quota tracking.

## Caveats

- The Anthropic-compatible providers should accept the full Claude Code request shape; not all proxies and self-hosted gateways implement everything (especially the `system` prompt format and tool-use protocol). If a provider silently drops fields, agents may behave oddly.
- Gateway providers translate tool calls and vision payloads, but lossy edge cases exist around streaming partial messages. Test on a small turn before running long agent sessions on a new provider.
- The [Usage panel](usage-and-metrics.md#usage-panel) reads subscription limits for Claude, Codex, and Antigravity. The billing of other providers is not visible inside Owlroom.

## See also

- [Ollama](providers/ollama.md), [OpenAI & Codex](providers/openai-codex.md), and [Antigravity](providers/antigravity.md) — per-provider setup pages
- [Agent configuration](agent-configuration.md) — model selection, effort, thinking, and which knobs apply per provider
- [Authentication](authentication.md) — credential handling for the default Anthropic backend
