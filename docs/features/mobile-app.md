# Mobile app (iPhone)

Owlroom ships a first-party iOS client (built with Tauri 2 Mobile) that pairs with a running Owlroom desktop or a headless `owlroom-server` and lets you drive chat sessions from your phone — browse workspaces, send prompts, watch agents stream replies, answer `AskUserQuestion` prompts, and approve `ExitPlanMode` plans.

> [!NOTE]
> **Status**
>
> The mobile app is unfinished and there is no ready-made build. Pairing, browsing, chat and approvals work; packaging for phones and Keychain storage do not exist yet.

## What's there today

- **Encrypted WebSocket transport** — same WSS + TOFU-pinned TLS the desktop's remote-workspace feature uses (see [Remote machines](remote-workspaces.md)). No protocol changes on the wire.
- **Chat with agents that run inside the app**, such as Codex: send prompts, answer questions, approve plans.
- **Claude sessions: send only.** On a desktop host you can send a prompt to a Claude session that has [Remote](working-together.md#let-somebody-in) turned on. The reply shows on the computer, not on the phone.
- **QR pairing** — the desktop's **Share this machine** modal renders the connection string as a QR code. Open the iOS app, tap **Scan to pair**, point at the QR, done.
- **Headless server support** — works against both the GUI's embedded server and a standalone `owlroom-server` daemon. For headless deployments, the iOS app's **Advanced** entry lets you paste a connection string by hand instead of scanning.

## Pairing flow

### Option A — pair with the desktop GUI

1. On the desktop, click **Share** at the bottom of the sidebar. The desktop starts serving on port 7683 (inside the app itself, so the phone drives the same sessions you see on the desktop) and shows a connection string of the form `owlroom://hostname:7683/<pairing-token>`.
2. The same modal now shows that string as a QR code.
3. On the iPhone, open **Owlroom**, tap **Scan to pair**, and point the camera at the QR. The app reads the host, port, and one-time pairing token, opens a WSS connection, exchanges the pairing token for a long-lived session token, and persists the session token in the app's sandboxed data directory (iOS Data Protection encrypts the sandbox at rest). Migrating to the iOS Keychain via a custom Swift plugin is on the follow-up list — see [What the iOS app cannot do today](#what-the-ios-app-cannot-do-today).
4. The phone navigates to the workspace list. Tap a workspace to open it; tap a chat session to start sending prompts.

The pairing token stays valid until it is regenerated, so the same QR pairs additional devices. To stop new devices from pairing (and revoke every paired device), regenerate it with `owlroom-server regenerate-token`.

### Option B — pair with a headless server

If you're running `owlroom-server` on a Linux VM or Mac mini without a GUI, there's no desktop modal to scan. Use one of:

- **Copy-paste** — start the server and copy the printed `owlroom://...` connection string. On the iPhone, tap **Scan to pair** → **Advanced** → **Enter connection string** and paste it.
- **`owlroom-server show-connection-string`** — prints the current string without restarting the server. Paste it into the iOS app's Advanced entry.
- **mDNS** — if your phone and the server are on the same Wi-Fi network, the server's mDNS advertisement (`_owlroom._tcp.local.`) is not used by the phone yet. Use copy and paste.

See [Remote machines → Headless server](remote-workspaces.md#headless-server-standalone) for the full headless install + run flow.

## Security model

- TLS 1.2+ with a self-signed certificate; the iOS app pins the certificate fingerprint on first pair (TOFU — Trust On First Use). If the fingerprint changes on a later connection (server reinstalled, MITM, IP reuse), the app refuses to connect and displays the mismatch.
- **What TOFU does and doesn't protect on the first pair**: pinning the fingerprint protects every connection *after* the initial pair. The initial pair itself happens with `expected_fingerprint = None` — the app accepts whatever cert is presented and pins it. If an attacker sits between your phone and the server during that first connection (e.g. malicious Wi-Fi), they can substitute their own cert and the app will trust it forever. The pairing token in the QR is the out-of-band authenticator that closes this gap — an attacker can't produce the same token without seeing the QR — but for that to hold, the QR scan must happen over a trusted channel (your own screen, not a screen-share or photo of the QR posted publicly). Treat the QR like a password during pairing.
- The pairing token is a 32-byte cryptographically random value, base64-encoded. It's transmitted once over the already-encrypted WSS to exchange for a session token; the session token is the long-lived credential persisted in the app's sandboxed data directory (iOS Data Protection encrypts at rest).
- Regenerating the pairing token (`owlroom-server regenerate-token`) revokes all existing session tokens — useful if you lose your phone.
- The app sandbox is scoped to the Owlroom bundle ID; another app on the same device cannot read it. (When the Keychain plugin lands as a follow-up, credentials move there for the additional "survives uninstall" property.)

## What the iOS app cannot do today

These are missing:

- **No agent runtime on the phone.** All `claude` subprocesses run on the paired desktop or server — the phone is a thin remote-control client. (This is what makes a single-codebase Tauri Mobile build feasible.)
- **No diff viewer / terminal / file editor / voice.** These desktop features stay on the desktop; the mobile app focuses on chat.
- **No factory views.** [Factories](factories.md) have no board or controls on the phone. You can still chat in a factory worker's or the lead's session.
- **No file-mention attachments.** Sending images, screenshots, or files alongside a prompt isn't wired yet.
- **No push notifications.** Agent-finished and `AskUserQuestion` events come in over the active WSS connection only; close the app and you'll miss prompts until you reopen.
- **Not on the App Store or TestFlight.** You build it and install it on your own iPhone with Xcode.

## Privacy implications

The mobile app inherits the same single-account contract as desktop sharing — agents on the server run under the server machine's Claude credentials, not the phone's. The [Pro/Max account-sharing note on remote machines](remote-workspaces.md) applies identically: pair only your own devices to a server tied to your own subscription.

Camera access is requested only when you tap **Scan to pair**. The QR scan happens entirely on-device — the camera frame is never transmitted off the phone.
