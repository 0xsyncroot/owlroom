# Notifications and sounds

Owlroom calls you when an agent needs an answer, when it finishes and when something goes wrong. It stays quiet about the session you are looking at. You can choose a sound for each kind of event, or use a sound pack from [OpenPeon](https://peonping.github.io/registry/packs/).

## Events

Five events can play a sound:

| Event | Setting key | Fires when… |
|-------|-------------|-------------|
| **Agent question** | `notification_sound_ask` | An agent waits for you: a question, a plan, or a permission in a [Claude session](claude-sessions.md#answer-claude). Also when somebody [tags you](working-together.md#tag-people). |
| **Plan ready** | `notification_sound_plan` | An agent has a plan for you to review. |
| **Work complete** | `notification_sound_finished` | The agent has finished its turn. |
| **Error** | `notification_sound_error` | The agent run failed. |
| **New session** | `notification_sound_session_start` | A new agent session has been kicked off. |

## Tags

When somebody tags you with `@`, a notice such as "Mai tagged you in Checkout" appears at the top right of the Owlroom window for 12 seconds. A click opens the session. While another app is in front or the window is hidden, the notice also comes from the system. The session also gets a purple dot. See [Tag people](working-together.md#tag-people).

## Settings

Open **Settings → Keyboard and notifications**:

- **Sound source**: Owlroom's own sound and those of your system, or an OpenPeon sound pack
- **Volume** (0–100%)
- **Mute all sounds**, which keeps your choices
- **Event sounds**: one sound for each event above. **None** turns one off.
- **Notification command**: your own command, see [below](#custom-notification-command)

## Which sound plays

For each event Owlroom uses the first of these that is set:

1. The **per-event** setting (e.g. `notification_sound_finished`)
2. The **global** notification sound, if set
3. The legacy `audio_notifications` toggle, if it's set to `false` (silences notifications)
4. **Owlroom**, its own sound

## OpenPeon sound packs

[OpenPeon](https://peonping.github.io/registry/packs/) is a community sound-pack registry. Each pack ships a set of category-tagged sound files that map onto Owlroom's notification events (`input.required`, `task.acknowledge`, `task.complete`, `task.error`, `session.start`).

Switching the **sound source** in Settings to "OpenPeon" reveals a pack browser that lets you:

- Search the public registry by name, language, or category
- **Install** a pack (Owlroom downloads a tarball of the pack's source ref from GitHub and extracts it locally)
- **Update** an installed pack by re-downloading its current source ref
- **Delete** an installed pack
- Switch the **active pack** from the list of installed ones

The relevant settings keys (for the curious) are `cesp_active_pack`, `cesp_volume`, and `cesp_muted`.

### Who owns the sounds

Other people make the packs, and Owlroom does not check them. Some use voices or sounds from films and games. Before you use a pack at work or in a recording, check that you may.

A melodic one to start with is **[Elise](https://github.com/utensils/openpeon-elise-soundpack)** by Utensils. It is built around Beethoven's *Für Elise* and is in the in-app browser.

## Tray and system notifications

Notifications also work while Owlroom is minimised, hidden behind another app, or in the system tray. Closing the window keeps it in the tray while Claude works, this machine is shared or you are connected to another one. The first time, a notice tells you so.

A Claude session tells you something in this way when it is not in front of you: another app is in front, or another session is open.

| When | Title | Text |
|------|-------|------|
| Claude asks a question | The session's name | The question |
| Claude needs your OK, or has a plan | The session's name | What Claude wants to run, or the plan's title |
| Claude is done | The session's name | How its answer begins |
| The turn ended with an error | The session's name | That it ended with an error |
| Somebody tags you | "Mai tagged you" | The message |

A newer notice of a session replaces the one before. When many sessions end their turns together, only the first three show; the dots in the sidebar tell about the others. A session that a [lead session](lead-sessions.md) opened does not tell when it is done.

Native notifications are integrated with the system tray:

- macOS uses `mac-notification-sys` for click-to-navigate banners
- Linux uses `tauri-plugin-notification`
- Windows shows them at the bottom right, under the name Owlroom. A click opens the session, also later in the notification center, where a missed notice stays. **Settings → System → Notifications** in Windows can turn them off. Windows 11 only shows them for apps in the start menu, so Owlroom adds itself there when it starts

The tray icon and the dots in the sidebar show which sessions need you, also with the sound off.

## Sounds by platform

Sound playback is platform-specific and uses each OS's native audio path:

- **Owlroom** (the default) is the same on every system: an owl that calls three times, for less than a second. It is part of the app, so you know that Owlroom called and not another program. When several sessions call at the same moment, you hear it once.
- **macOS** — plays the other sounds, AIFF files from `/System/Library/Sounds`, via `afplay`. The sound dropdown enumerates the same directory.
- **Linux** — plays via `paplay`, `ffplay` or `canberra-gtk-play`, whichever is there.
- **Windows** — has two paths depending on which kind of sound is playing:
  - **Owlroom's sound and system sounds** (the dropdown items resolved from `%WINDIR%\Media`, typically `C:\Windows\Media`) play via the `PlaySoundW` Win32 API, without a decoder. The volume slider works for Owlroom's sound; system sounds play at the volume of Windows. To get the usual notification sound of Windows back, choose **Windows Notify System Generic**.
  - **Sound packs (OpenPeon)** decode in-process via [`rodio`](https://crates.io/crates/rodio) (cpal + Symphonia). WAV, MP3, and OGG all work, and the volume slider attenuates per-call playback exactly the way it does on macOS / Linux.

The split is intentional: short sounds don't need a decoder pipeline, and rodio is only spun up when a user actually opts into a sound pack.

## Custom notification command

**Settings → Keyboard and notifications → Notification command** runs a command of your own for each notification, for example to send a message to a chat. The command gets the [environment variables](settings.md#environment-variables) of the session.

The command runs in your platform's default shell:

- **macOS / Linux** — `sh -c "<your command>"`
- **Windows** — `cmd.exe /S /C "<your command>"`. If you need bash semantics, just call it explicitly: `bash -c "..."` (e.g. via Git Bash or WSL).

This is independent of the sound system: you can use it together with sound packs, or instead of them.
