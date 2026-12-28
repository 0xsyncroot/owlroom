# Contributing

Bug reports, ideas and pull requests are welcome. Use the [issues](https://github.com/0xsyncroot/owlroom/issues) for bugs and ideas. For a security problem, read [SECURITY.md](SECURITY.md) first.

## Build and check

The [README](README.md#build-and-install) lists what to install. Then:

```sh
make setup         # fetch the dependencies
make dev           # run the app from source; on Windows .\scripts\dev.ps1
make check         # format, lint, types and tests
make check-tauri   # lint and tests of the desktop app crate
```

`make` alone lists all targets. How the code is built up, and the rules for changes, are in [AGENTS.md](AGENTS.md). They hold for people and for coding agents.

## Send a change

Everybody can: you need no invitation and no access to this repository. Fork it, push a branch to your fork, and open a pull request against `main`.

1. Keep one topic in one pull request.
2. Run the checks for what you changed, and say in the pull request which ones ran.
3. Change the docs in `site/src/content/docs` and the "Unreleased" part of `CHANGELOG.md` when users notice the change.
4. Write commit headers like `fix: keep the window open while Claude works`, at most 100 characters. The type is one of these:

   - for changes that users notice: `feat`, `fix`, `perf`
   - for the rest: `docs`, `refactor`, `style`, `test`, `build`, `ci`, `chore`, `revert`

Your change is published under the [Apache License 2.0](LICENSE).

## Start CI: the label `ci`

A push or a new pull request starts nothing, to save build time. When a pull request is ready to be merged, a maintainer adds the label **`ci`**. That runs `make check` and `make check-tauri` once on Linux.

- After more commits, take the label off and put it on again to run it again. A new run stops the older one of the same pull request.
- Only the labels on this page start something.
- Maintainers can also start it by hand: **Actions → CI → Run workflow**.
- You don't have to wait for a maintainer. Turn on **Actions** in your fork and start **CI** there on your branch, in the same way.

## Who can do what

| | Everybody | Maintainers |
|---|---|---|
| Open issues and pull requests, run CI in their own fork | yes | yes |
| Add the labels `ci`, `release`, `claude`, `codex` and `develop`, start a workflow here | no | yes |
| Merge, push a tag, publish a release | no | yes |

A maintainer is somebody with write access. Checks of a pull request get a token that can only read and no secrets, so they also run for a fork. Read a change to `.github/`, `Makefile`, `scripts/` or a `build.rs` before you add the label: CI runs it.

## Let Claude or Codex work on an issue

1. **Analysis.** Claude or Codex reads the code and writes into the issue what it found and what it would change. This starts by itself for a new issue, or when a maintainer adds the label **`claude`** or **`codex`**. It can only read.
2. **Decision.** A maintainer reads the analysis and comments what should be different. The label **`develop`** says yes.
3. **Development.** The same agent builds what the newest analysis and the maintainers' comments after it say, and opens a draft pull request. It never sees the issue itself, only what the maintainer has read. It can't change `.github/`, and nobody has checked its work yet: add `ci`, read it and merge it like any other pull request.

To try a step again, take the label off and put it on again. After 10 new issues in 24 hours, new ones wait for a label, because each analysis costs money.

It is off until the owner sets it up, under **Settings → Secrets and variables → Actions**:

- **Claude:** the secret `ANTHROPIC_API_KEY`, or `CLAUDE_CODE_OAUTH_TOKEN` with the output of `claude setup-token`, which uses the limits of a Claude subscription. An analysis stops at about 2 US dollars, a development at about 15.
- **Codex:** the secret `OPENAI_API_KEY`. Set a limit for its project at OpenAI, because the workflow has none. Under **Actions → General**, also allow `openai/codex-action@*`.
- **Analyse new issues by themselves:** the variable `ISSUE_AGENT` with the value `claude` or `codex`. Without it, only the labels start something.
- **Open the pull request by itself:** **Actions → General → Allow GitHub Actions to create and approve pull requests**. Without it, the agent pushes a branch and leaves a link in the issue.

## Make a release

The app for Linux, Windows and macOS is built only when a maintainer starts it. For version 0.0.2, for example:

1. Set `version = "0.0.2"` in the five `Cargo.toml` files (the root, `src-tauri`, `src-server`, `src-cli`, `src-mobile`). Then run `cargo update --workspace`, which writes the version to `Cargo.lock`.
2. In `CHANGELOG.md`, change the heading `## Unreleased` to `## 0.0.2 - 2026-12-31`, and put a new, empty `## Unreleased` above it. This section becomes the text of the release.
3. Get both onto `main` and start the build, in one of two ways:
   - **With a merge:** put the label **`release`** on the pull request before you merge it. The merge starts the build and the checks of CI. When a check fails, there is no draft.
   - **By hand:** when both are on `main`, **Actions → Release → Run workflow**. Tick the box to run the checks of CI, too.
4. Wait for the draft. The build stops at once when the changelog has no section for the version, or when the tag `v0.0.2` is already on another commit.
5. Open the draft under **Releases**, try the files, and click **Publish release**. Nobody sees the draft before that. Publishing also makes the tag `v0.0.2`.

When one system can't be built, such as when GitHub has no macOS machine, start **Actions → Release what is built** with the number of that run. It makes the draft from the files that are there, and builds nothing again.

A merge without the label builds nothing, and words such as "release" in a title or a commit don't count. A label that you add after the merge comes too late; start it by hand then.

Pushing the tag `v0.0.2` yourself starts the same build, without the checks. It is slower the next time: GitHub shares the compiled code of other people's crates between runs on `main`, but not between tags. It deletes that code when nothing used it for 7 days.

To see the text of a release before you start it, run `.github/scripts/release-notes.sh 0.0.2`.

The files are not signed, because the project has no certificates. The release text says so. The app does not update itself; people install a new version over the old one.
