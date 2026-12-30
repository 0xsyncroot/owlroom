# Guides

## Getting started

- [Installation](getting-started/installation.md): Download Owlroom for Windows, macOS or Linux, and update it.
- [Your first session](getting-started/first-workspace.md): Add a project, answer Claude's first question, and send your first message.
- [Workflow](getting-started/workflow.md): How work in Owlroom goes: message, check, repeat, merge.

## Core features

- [Sessions side by side](features/parallel-agents.md): Run several agents at the same time in the same project.
- [Claude sessions](features/claude-sessions.md): Every session runs the real Claude Code. Use it as a chat or as a terminal, and see at a glance which session needs you.
- [Claude, Codex and Antigravity in one session](features/switch-agents.md): Hand a session from Claude to Codex or Antigravity and back. The conversation goes with it.
- [Working together](features/working-together.md): Let people on other machines into a session, tag them when you need an answer, and see who asked and decided what.
- [Lead sessions](features/lead-sessions.md): Say what you want done. One Claude session splits the work and opens the sessions it needs.
- [Many sessions on small machines](features/many-sessions.md): How Owlroom behaves on virtual machines without a graphics card, how much memory sessions need, and how to use less.
- [Dashboard](features/dashboard.md): See every session on every connected machine, answer the ones that wait for you first, and check usage.
- [Factories](features/factories.md): A lead agent that plans a backlog and runs worker and reviewer agents in their own workspaces, with a board you watch and approve from.
- [Factory review loops](features/factory-review-loops.md): Per-reviewer prompts and the review loop a factory recipe's review role can carry, and the three ways to write them.
- [Watching a factory](features/factory-oversight.md): The factory's Overview, board cards, Tracks, all-factories table, the glyphs they use, health, and stalled work.
- [Git worktrees](features/git-worktrees.md): Sessions that have their own copy of the project's files.
- [Code from forks](features/untrusted-code.md): What Owlroom keeps off in a workspace made from a fork pull request, and how to allow it.
- [Checkpoints and forking](features/checkpoints-and-forking.md): Roll a session back to an earlier state, or fork a workspace from any point in its history into a new branch.
- [Diff viewer](features/diff-viewer.md): See all changed files beside the chat, with added and removed lines, changed words and the lines around them.
- [File editor](features/file-editor.md): Read and edit the files of a project beside the chat, with Markdown and web pages shown as they look.
- [Integrated terminal](features/integrated-terminal.md): Multi-tab terminal with xterm.js, running in the folder each session works in.
- [Task history](features/task-history.md): Review current and previous agent task lists for a workspace.
- [Nested agents](features/nested-agents.md): See and stop the agent CLIs a chat's scripts start, such as a review script that runs claude -p, codex exec and cursor-agent.
- [Notifications and sounds](features/notifications.md): When Owlroom calls you, a sound for each kind of event, and OpenPeon sound packs.
- [Voice input](features/voice-input.md): Speak prompts directly into the chat composer using Apple Speech, the Windows Speech API (SAPI 5.4), on-device Distil-Whisper, or the Web Speech API.
- [Keyboard shortcuts](features/keyboard-shortcuts.md): Complete keyboard shortcut reference for Owlroom.
- [Theming](features/theming.md): 14 built-in themes plus custom theme support for Owlroom.
- [Internationalization](features/internationalization.md): Use Owlroom in your language — seven languages ship today, with runtime switching and English fallback.

## Agent providers

- [Agent providers](features/providers.md): Run Owlroom agents against Ollama, OpenAI, native Codex, or Google Antigravity instead of the default Claude Code path — architecture and capability differences, with deeper setup pages for each.
- [Ollama](features/providers/ollama.md): Run Owlroom agents against local LLMs via Ollama — no API key, no gateway translation, all on-device.
- [OpenAI & Codex](features/providers/openai-codex.md): Run Owlroom agents through the OpenAI API gateway or through the Codex CLI app-server.
- [Antigravity](features/providers/antigravity.md): Run Owlroom agents through Google Antigravity's native Agent Client Protocol (ACP) harness (`agy acp`).

## Agent workflow

- [Agent configuration](features/agent-configuration.md): Configure models, reasoning effort, thinking blocks, and other agent settings.
- [Plan mode](features/plan-mode.md): Have the agent draft a plan and wait for your approval before running tools or modifying files.
- [Workflows](features/workflows.md): Watch Claude Code's multi-agent Workflow runs unfold in the transcript, with a live phase and agent tree.
- [Agent scheduling](features/agent-scheduling.md): Native wakeups, recurring routines, and monitored background tasks.
- [Artifacts](features/documents.md): Agents publish self-contained HTML pages you can read beside the chat, search, revise, compare and restore.
- [Rich blocks](features/rich-blocks.md): Agents show numbers, decisions, plans, screenshots and code as drawn blocks in chat, and the same blocks work inside artifacts.
- [Slash commands](features/slash-commands.md): Built-in shortcuts, project-level custom commands, and how plugins contribute their own.
- [Pinned prompts](features/pinned-prompts.md): Named prompt shortcuts that appear above the chat composer for fast, repeatable workflows.
- [Authentication](features/authentication.md): Sign in to Claude with your subscription or with an API key and an optional base URL, and what Owlroom does with each.
- [Multiple Claude accounts](features/claude-accounts.md): Sign in to more than one Claude account and choose which accounts each repository's workspaces may use.
- [Usage and metrics](features/usage-and-metrics.md): See how much of each plan is left, and what your agents did, from data on your own machine.

## Integrations

- [SCM providers](features/scm-providers.md): Pull request status, CI checks, and plugin support for other providers.
- [Project page](features/project-view-issues-prs.md): The page behind a project in the sidebar, with its active workspaces, open pull requests, one-click reviews and archived workspaces.
- [MCP servers](features/mcp-servers.md): Detect, configure, and supervise Model Context Protocol servers per repository.
- [Per-repo settings](features/per-repo-settings.md): Custom instructions, setup and archive scripts, and branch preferences for each repository.
- [Required inputs](features/required-inputs.md): Per-repo declared values that every new workspace must supply — exposed as environment variables to the agent, terminal, and scripts.
- [Claude Remote Control](features/claude-remote-control.md): Use Claude Code's own remote control from a Claude session in Owlroom.

## Remote and CLI

- [Remote machines](features/remote-workspaces.md): Pair two machines, run a server without a screen, and work on another machine's projects.
- [Mobile app (iPhone)](features/mobile-app.md): Pair your iPhone with a running Owlroom desktop or headless server to drive chat sessions remotely.
- [Command-line client](features/cli-client.md): Drive the running Owlroom desktop app from the terminal — script workspaces, dispatch prompts, and orchestrate multi-workspace fan-outs.

## Settings and trust

- [Settings](features/settings.md): Every setting in Owlroom, what it does and its default.
- [Shell environment](features/shell-environment.md): How Owlroom inherits PATH and env vars from your shell init when launched from Finder, Dock, or a Linux desktop launcher.
- [Diagnostics and logging](features/diagnostics.md): Where Owlroom writes its logs, how to change verbosity, and how to capture frontend errors for bug reports.
- [Community registry trust model](features/community-registry-trust.md): How Owlroom verifies the integrity of community themes, plugins, and grammars.
- [Privacy](privacy.md): Which data goes where when you use Owlroom, and how to stop what need not be sent.
