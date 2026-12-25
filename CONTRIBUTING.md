# Contributing

Bug reports, ideas and pull requests are welcome. Use the [issues](https://github.com/0xsyncroot/co-claude/issues) for bugs and ideas. For a security problem, read [SECURITY.md](SECURITY.md) first.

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

1. Keep one topic in one pull request.
2. Run the checks for what you changed, and say in the pull request which ones ran.
3. Change the docs in `site/src/content/docs` and the "Unreleased" part of `CHANGELOG.md` when users notice the change.
4. Write commit headers like `fix: keep the window open while Claude works`, at most 100 characters. The type is one of these:

   - for changes that users notice: `feat`, `fix`, `perf`
   - for the rest: `docs`, `refactor`, `style`, `test`, `build`, `ci`, `chore`, `revert`

Your change is published under the [MIT License](LICENSE).

## Start CI: the label `ci`

A push or a new pull request starts nothing, to save build time. When a pull request is ready to be merged, a maintainer adds the label **`ci`**. That runs `make check` and `make check-tauri` once on Linux.

- After more commits, take the label off and put it on again to run it again. A new run stops the older one of the same pull request.
- Other labels start nothing.
- Maintainers can also start it by hand: **Actions → CI → Run workflow**.

## Make a release: the tag `vX.Y.Z`

Only a version tag builds the app for Linux, Windows and macOS. Nothing else starts it. For version 0.31.0, for example:

1. Set `version = "0.31.0"` in the five `Cargo.toml` files (the root, `src-tauri`, `src-server`, `src-cli`, `src-mobile`). Then run `cargo update --workspace`, which writes the version to `Cargo.lock`.
2. In `CHANGELOG.md`, change the heading `## Unreleased` to `## 0.31.0 - 2026-12-31`, and put a new, empty `## Unreleased` above it. This section becomes the text of the release.
3. Commit both and get them onto `main`.
4. Tag that commit and push the tag:

   ```sh
   git tag v0.31.0
   git push origin v0.31.0
   ```

5. Wait for **Actions → Release**. It stops at once when the tag does not match the version, or when the changelog has no section for it.
6. Open the draft under **Releases**, try the files, and click **Publish release**. Nobody sees the draft before that.

To see the text of a release before you tag it, run `.github/scripts/release-notes.sh 0.31.0`.

The files are not signed, because the project has no certificates. The release text says so. The app does not update itself; people install a new version over the old one.
