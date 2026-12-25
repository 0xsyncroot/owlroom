
## Files

| System | File |
|---|---|
| Windows 10 and 11, x64 | `…_x64.zip` |
| The same, for a computer without WebView2 and without internet | `…_x64_offline.zip` |
| Ubuntu 22.04, Debian 12 and newer, x64 | `…_amd64.deb` |
| macOS 11 and newer, Apple silicon | `…_aarch64.dmg` |

**Windows:** there is nothing to install. Extract the zip and open `Owlroom.exe`. If it says that WebView2 is missing, use the `offline` zip: it has Microsoft's installer in it, and Owlroom runs it for you.

You also need [Claude Code](https://code.claude.com/docs/en/setup), installed and signed in.

**These files are not signed**, because the project has no certificates. Your system warns when you open them:

- **Windows:** click **More info**, then **Run anyway**.
- **macOS:** open the app once and close the warning. Then go to **System Settings → Privacy & Security** and click **Open Anyway**.

`SHA256SUMS` has the checksums. To update, put the new version in the place of the old one; the app does not update itself.

Owlroom is based on [Claudette](https://github.com/utensils/Claudette) by Utensils. It is not an official Anthropic product. The licenses of other people's work are in `THIRD-PARTY-LICENSES.txt`.
