# Security

## Report a problem

Please do not open a public issue for a security problem.

Go to the [Security page of this repository](https://github.com/0xsyncroot/co-claude/security) and click **Report a vulnerability**. Only you and the maintainer can read the report.

Please write what happens, how to repeat it, your system, and the commit you built. Leave out real tokens, connection strings and private code.

There is no promised answer time.

## Which versions get fixes

Only the newest state of `main`. There are no releases yet.

If the problem is also in the original project, please tell [Claudette](https://github.com/utensils/Claudette) too. For a problem in Claude Code itself, report it to Anthropic.

## Known and intended

These are not security problems by themselves:

- Sessions open with `--dangerously-skip-permissions` by default. Claude then runs commands without asking. **Settings → Claude → Open Claude with** changes it.
- Everyone who has the connection string of a shared machine can connect to it. In a session with Remote on they can make Claude run commands there. They can also open terminals, which reach every file of that user. **Reset pairing** makes a new string and disconnects everybody.
- Names and roles of people are not checked.
- Builds are not signed.

A way around one of the limits is a problem, and worth a report. Examples: reading a session that is not shared, connecting without the string, or running code from a project folder before somebody trusted it.
