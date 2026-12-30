# Installation

Download the file for your system from the [Releases page](https://github.com/0xsyncroot/owlroom/releases). A new version may come out for Windows first; take the newest one that has a file for your system. The files are not signed, so your system warns when you open them; the release notes say what to click.

On Windows there is nothing to install. Extract the zip to a folder that you keep, for example in your user folder, and open `Owlroom.exe`. The `owlroom` command is in the folder `cli`; [Settings can install it](../features/cli-client.md). Owlroom adds itself to the start menu, because Windows 11 only shows notices of apps that are there. To remove Owlroom, delete the folder and that entry.

The app does not update itself. See [Update](#update).

## What you need

- **Windows 10 or 11** with the WebView2 runtime, **macOS**, or **Linux**.
- **Claude Code**, installed and signed in.
- **git**. On Windows, take [Git for Windows](https://git-scm.com/downloads/win): it also brings Git Bash, in which [Claude's commands fail less often](../features/claude-sessions.md#commands-on-windows).

A graphics card is not needed. See [Many sessions on small machines](../features/many-sessions.md).

> [!NOTE]
> **WebView2 on Windows**
>
> Owlroom draws its window with Microsoft's WebView2 runtime. It is part of Windows 11 and of most Windows 10 systems. **Windows 10 LTSC does not have it.** When it is missing, Owlroom says so at the start and can open [Microsoft's download page](https://developer.microsoft.com/en-us/microsoft-edge/webview2/).
>
> For a computer without internet, take the zip with `offline` in its name. It has Microsoft's installer in the folder `webview2`, and Owlroom runs it when WebView2 is missing. That zip is about ten times as large.

## Install Claude Code

Owlroom runs the `claude` CLI that is on your machine. Install it and sign in once:

1. Follow the [Claude Code setup guide](https://code.claude.com/docs/en/setup).
2. Run `claude` in a terminal and finish the sign-in.

If `claude` is missing, a session shows "Claude is not installed". Other agents, such as Codex, need their own CLI; see [Agent providers](../features/providers.md).

## Update

Quit Owlroom first, also from the tray.

- **Windows:** extract the new zip over the old folder. When an older Owlroom still runs next to the clock, the new one says so and waits until you quit it.
- **Linux and macOS:** install the new file over the old one.

Your projects, sessions and settings are kept in the data folder, not in the app. See [Privacy](../privacy.md) for where that is.

### From Coclaude or Claudette

The app was called Coclaude before. If Coclaude or Claudette was on this machine, Owlroom goes on with its data and leaves it where it is, in `~/.claudette/` and in the data folder `claudette` with the file `claudette.db`. Where these pages say `~/.owlroom/` or `owlroom.db`, look there.

- Close the old app before you open Owlroom, and do not go back and forth between them. Both would use the same database.
- On Windows, uninstall the old app. Leave **Delete the application data** off.
- The commands are now called `owlroom` and `owlroom-server`. Install `owlroom` again under **Settings > General > Command line**.
- `.claudette.json`, `claudette://` links and the `CLAUDETTE_*` variables in your scripts keep working. New ones are called `.owlroom.json`, `owlroom://` and `OWLROOM_*`.

## Linux: native file dialogs

Owlroom's **Browse** buttons (add a project, attach files, settings) call into Tauri's dialog plugin, which on Linux routes through `org.freedesktop.portal.FileChooser`. The portal needs a running daemon **and** a backend implementing the FileChooser interface — full desktop environments (GNOME, KDE, Cinnamon, MATE, XFCE with its goodies) pull these in transitively, but minimal installs (Openbox-only, i3, sway with no DE) usually do not.

```bash
# Most desktops on Arch — install one matching your DE:
sudo pacman -S xdg-desktop-portal xdg-desktop-portal-gtk      # GTK-based (XFCE, MATE, Cinnamon)
sudo pacman -S xdg-desktop-portal xdg-desktop-portal-gnome    # GNOME
sudo pacman -S xdg-desktop-portal xdg-desktop-portal-kde      # KDE Plasma
sudo pacman -S xdg-desktop-portal xdg-desktop-portal-hyprland # Hyprland
```

When no portal is detected, Owlroom hides the Browse buttons and shows a hint. You can still paste paths into the text fields and drag files into the composer. Owlroom checks once at startup, so restart it after you install the portal.

## macOS permission prompts

macOS asks before an app uses some features. Two prompts, **Local Network** and **Notifications**, can appear at or shortly after the first launch. The others appear when you first use the feature that needs them.

### "Owlroom would like to find and connect to devices on your local network."

This is macOS's **Local Network** prompt (Sonoma 14+). It appears shortly after first launch because Owlroom runs an mDNS browser that discovers other Owlroom instances on your LAN to populate the **Nearby** section of the sidebar (used by [remote machines](../features/remote-workspaces.md)). The app only listens for others at this point. It announces itself when you click **Share this machine** or run `owlroom-server`.

- **Grant it** to see nearby Owlroom machines in the sidebar.
- **Deny it** and the app keeps working — the Nearby list just stays empty. Direct connections to a server by IP/hostname still work, since those don't need mDNS.
- Toggle later in **System Settings → Privacy & Security → Local Network → Owlroom**.

### "Owlroom would like to send you notifications."

The standard macOS notification prompt. It fires at first launch so the app can post native banners later for events like *agent finished a turn*, *agent is asking a question*, and *plan needs review*. See [Notifications](../features/notifications.md) for the per-event toggles inside the app.

- **Grant it** for OS-level banners and click-to-navigate (clicking a banner opens the session).
- **Deny it** and in-app indicators (sidebar badges, tray tooltip, optional custom sound) still work — only the native banners are suppressed.
- Toggle later in **System Settings → Notifications → Owlroom**.

### "Owlroom wants to use the microphone" / "speech recognition"

These appear the first time you click the microphone in the message box. See [Voice Input → Apple Speech](../features/voice-input.md#apple-speech) for the full setup.

### "Owlroom wants to control Terminal" (or "iTerm")

This is macOS's **Automation** prompt. It fires the first time you launch a TUI editor or open a session's folder in an external Terminal.app or iTerm2 window — Owlroom sends an Apple Event to ask the terminal app to open a new window `cd`'d into the worktree. Denying it disables that one launch target but doesn't affect anything else.

All of these can be reviewed or changed later in **System Settings → Privacy & Security**.

## Windows network prompt

When you click **Share** at the bottom of the sidebar, or run `owlroom-server`, Owlroom accepts connections from other machines on port 7683. Windows Defender Firewall may then ask whether to allow it. Until you share, the app accepts no connections from the network.

- Choose **Private networks**, unless you want to be reachable on a public network.
- Change it later in **Windows Security → Firewall & network protection → Allow an app through firewall**.

## Next step

[Start your first session](first-workspace.md).
