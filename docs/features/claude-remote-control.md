# Claude Remote Control

Claude Remote Control is a feature of the `claude` CLI. It lets you follow and continue a session from claude.ai or the Claude mobile app, while Claude keeps running on your computer.

Its page exists only in Claude Code's own terminal, which a [Claude session](claude-sessions.md) in Owlroom doesn't have. So start it in a terminal tab:

1. Open a terminal tab in the project with **+** → **Terminal**.
2. Type `claude`, then `/remote-control`, and follow what Claude shows.

That Claude has a conversation of its own, beside the sessions in the sidebar.

Owlroom has no button for this and does not show its state. It is not the same as the **Remote** button at the top of a session. For plans, requirements and limits, see [Remote Control](https://code.claude.com/docs/en/remote-control) in the Claude Code documentation.

> [!WARNING]
> **Use your own account only**
>
> Remote Control uses the Claude account the CLI is signed in with. [Anthropic's Consumer Terms](https://www.anthropic.com/legal/consumer-terms) do not allow you to make your account "available to anyone else". Connect only devices signed in to your own account.

To work in one session with other people, use Owlroom's own [Remote](working-together.md) instead.
