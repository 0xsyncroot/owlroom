use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use owlroom::claude_sessions::Typing;
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::shell::detect_user_shell;
use crate::pty_frame::{self, OnOutput, OutputChannel};
use crate::state::{AppState, PtyHandle};

#[derive(Clone, Serialize)]
struct PtyOutputPayload {
    pty_id: u64,
    data: Vec<u8>,
}

#[derive(Clone, Serialize)]
struct PtyExitPayload {
    pty_id: u64,
    /// `None` when unknown.
    code: Option<i64>,
}

#[tauri::command]
pub async fn detect_shell() -> Result<String, String> {
    let (shell, _) = detect_user_shell();
    Ok(shell)
}

/// Configure the standard environment variables for an Owlroom PTY session.
///
/// xterm.js implements xterm-compatible escape sequences, so we set `TERM`
/// accordingly. Without this, release builds launched from Dock/Finder
/// inherit a minimal launchd environment with no `TERM`, causing doubled
/// input and broken `clear`/`tput`.
fn configure_pty_env(cmd: &mut CommandBuilder) {
    cmd.env("TERM", "xterm-256color");
    cmd.env("OWLROOM_PTY", "1");
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
#[tracing::instrument(
    target = "owlroom::pty",
    skip(on_output, app, state),
    fields(
        workspace_id = %workspace_id,
        workspace_name = %workspace_name,
        branch = %branch_name,
        pty_id = tracing::field::Empty,
    ),
)]
pub async fn spawn_pty(
    working_dir: String,
    workspace_name: String,
    workspace_id: String,
    root_path: String,
    default_branch: String,
    branch_name: String,
    // Where the output goes, as raw frames (`pty_frame`). Without it, as
    // `pty-output` events.
    on_output: OnOutput,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<u64, String> {
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("Failed to open PTY: {e}"))?;

    // On Windows, worktree paths created before the `\\?\`-stripping fix
    // landed may still be stored in the DB as verbatim paths. `cmd.exe`
    // refuses to chdir into a verbatim path and falls back to C:\Windows,
    // which is exactly the symptom we just fixed at creation time. Strip
    // here too so existing workspaces open in the right directory without
    // a data migration.
    let working_dir = owlroom::path::strip_verbatim_prefix(&working_dir).to_string();

    // Use our own shell detection rather than portable-pty's
    // `new_default_prog()`. The portable-pty default is `$SHELL`-or-/bin/sh
    // on Unix and `%ComSpec%`-or-cmd.exe on Windows; the latter is the
    // bug we're fixing here — `cmd.exe` doesn't load any user-side
    // profile, so the integrated terminal on Windows looks nothing like
    // the user's regular shell. `detect_user_shell` prefers `pwsh.exe`
    // (PowerShell 7+) and falls back through `powershell.exe`,
    // `%ComSpec%`, and finally `cmd.exe`. Both PowerShell flavours
    // auto-load `$PROFILE` when launched interactively in a ConPTY, so
    // no extra args are needed; cmd honours its registry-based AutoRun
    // for the same reason.
    let (shell_path, _shell_type) = detect_user_shell();

    // Resolve the env-provider layer for this workspace.
    // Unlike the agent spawn path, the PTY hosts an interactive shell that
    // runs the user's profile — so ~/.zprofile / ~/.bashrc / direnv shell
    // hooks will ALSO layer env on top of whatever we set here. The result
    // is: our OWLROOM_* markers + direnv/mise/dotenv/nix-devshell env is
    // the "base" the shell inherits; the user's shell profile runs after
    // and can override/add if they want.
    // Look up repo_id once: same DB open feeds both the per-repo
    // env-provider disable set AND the `WorkspaceInfo.repo_id` that
    // routes per-repo plugin overrides (Environment subsection of
    // Repo Settings) through to the runtime.
    let (repo_id_opt, disabled_env_providers) = {
        use owlroom::db::Database;
        Database::open(&state.db_path)
            .ok()
            .map(|db| {
                let repo_id = db
                    .list_workspaces()
                    .ok()
                    .and_then(|ws| {
                        ws.into_iter()
                            .find(|w| w.id == workspace_id)
                            .map(|w| w.repository_id)
                    })
                    .unwrap_or_default();
                let disabled = if repo_id.is_empty() {
                    Default::default()
                } else {
                    crate::commands::env::load_disabled_providers(&db, &repo_id)
                };
                let repo_opt = (!repo_id.is_empty()).then_some(repo_id);
                (repo_opt, disabled)
            })
            .unwrap_or_else(|| (None, Default::default()))
    };
    let ws_info = owlroom::plugin_runtime::host_api::WorkspaceInfo {
        id: workspace_id.clone(),
        name: workspace_name.clone(),
        branch: branch_name.clone(),
        worktree_path: working_dir.clone(),
        repo_path: root_path.clone(),
        repo_id: repo_id_opt,
        code_trust: Some(owlroom::code_trust::for_workspace_at(
            &state.db_path,
            &workspace_id,
        )),
    };
    let mut resolved_env = {
        // Snapshot the plugin registry — `plugins_snapshot` releases
        // the outer RwLock immediately so opening the Plugins
        // settings page (which awaits `list_owlroom_plugins`) is
        // never blocked by a slow PTY-spawn env resolve.
        let registry = state.plugins_snapshot().await;
        let (progress, output) =
            crate::commands::env::make_env_sinks(app.clone(), workspace_id.clone());
        owlroom::env_provider::resolve_with_registry_streaming(
            &registry,
            &state.env_cache,
            std::path::Path::new(&working_dir),
            &ws_info,
            &disabled_env_providers,
            Some(&progress),
            Some(output),
        )
        .await
    };
    // Layer the workspace's declared input values over the env-provider
    // stack so the interactive shell (and anything the user runs in it)
    // sees them. Reopening the DB here mirrors the rest of pty.rs — every
    // Tauri command opens its own `rusqlite::Connection` because the type
    // isn't `Send`.
    if let Ok(db) = owlroom::db::Database::open(&state.db_path) {
        crate::commands::env::merge_workspace_input_env(&db, &workspace_id, &mut resolved_env);
    }
    crate::commands::env::register_resolved_with_watcher(
        &state,
        std::path::Path::new(&working_dir),
        &resolved_env.sources,
    )
    .await;

    // When the env-nix-devshell provider detects a devshell for this
    // workspace, spawn the terminal as plain `nix develop` so it lands in
    // the workspace's own devshell — not whatever devshell the Owlroom
    // process inherited at launch. The wrap fires whenever the provider
    // is enabled and a `flake.nix` / `shell.nix` is present;
    // `nix_develop_wrap` returns `None` (plain shell) only when there is
    // genuinely nothing to enter — the provider is disabled, `nix` is
    // missing, or there's no flake. It is deliberately NOT gated on the
    // env-var probe succeeding: a flake that fails to evaluate surfaces
    // its error in the terminal rather than silently dropping the user
    // into a plain shell with the wrong toolchain.
    //
    // The wrap runs `nix develop` with NO `--command`, so it opens the
    // devshell's *own* shell. It must not launch the user's personal
    // interactive shell inside the devshell: that re-runs their full
    // shell profile (oh-my-zsh, `nix-daemon.sh`, and on nix-darwin the
    // `/etc/zshenv` `set-environment` reset), which hard-overwrites
    // `PATH` and strips the devshell back out. See issue #915.
    let nix_develop_argv =
        owlroom::env_provider::nix_develop_wrap(std::path::Path::new(&working_dir), &resolved_env);
    let wrapped_in_nix_develop = nix_develop_argv.is_some();
    let mut cmd = match nix_develop_argv {
        Some(argv) => {
            let mut c = CommandBuilder::new(&argv[0]);
            c.args(&argv[1..]);
            c
        }
        None => CommandBuilder::new(&shell_path),
    };
    cmd.cwd(&working_dir);
    configure_pty_env(&mut cmd);

    if !wrapped_in_nix_develop {
        for (k, v) in &resolved_env.vars {
            match v {
                // A provider-emitted PATH is merged with the app's enriched
                // PATH rather than applied verbatim. Otherwise a provider
                // that emits a narrow PATH would strip the terminal of
                // system tools — and before #915, env-nix-devshell emitted
                // no PATH at all, so the devshell toolchain never reached
                // the terminal. Mirrors the agent spawn path's
                // `apply_resolved_env_to_command`.
                Some(val) if k.as_str() == "PATH" => {
                    cmd.env("PATH", owlroom::env::merge_path_with_enriched(val));
                }
                // A provider that *unsets* PATH must not leave the terminal
                // with no PATH at all (a broken interactive shell). Fall
                // back to the enriched base — the same way the agent spawn
                // path's `agent_path` ignores a PATH removal.
                None if k.as_str() == "PATH" => {
                    cmd.env("PATH", owlroom::env::enriched_path());
                }
                Some(val) => cmd.env(k, val),
                // portable-pty's CommandBuilder inherits the base env, so
                // None-valued entries must be explicitly removed rather
                // than just skipped — otherwise the interactive shell
                // silently picks up the parent-process value.
                None => cmd.env_remove(k),
            }
        }
    }

    // Set workspace context env vars for scripts and tools. Applied AFTER
    // resolved_env so OWLROOM_* markers always win.
    let ws_env = owlroom::env::WorkspaceEnv {
        workspace_name,
        workspace_id,
        workspace_path: working_dir.clone(),
        root_path,
        default_branch,
        branch_name,
        session_vars: Vec::new(),
    };
    for (k, v) in ws_env.vars() {
        cmd.env(k, v);
    }

    let child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("Failed to spawn shell: {e}"))?;

    owlroom::process::ends_with_us::terminal(child.process_id());

    // Drop slave — we only need the master side.
    drop(pair.slave);

    let pty_id = state.next_pty_id();
    tracing::Span::current().record("pty_id", pty_id);

    // Take reader and writer from the master.
    let reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| format!("Failed to clone PTY reader: {e}"))?;

    let writer = pair
        .master
        .take_writer()
        .map_err(|e| format!("Failed to take PTY writer: {e}"))?;
    let (writer, typing) = Typing::of(writer);

    // Spawn the foreground-process-group polling task. This drives the
    // sidebar command indicator without requiring shell-side cooperation.
    // Skipped on Windows (no POSIX process groups) and if we can't read
    // either the master FD or the shell's pid.
    let tracker_cancel = {
        #[cfg(unix)]
        {
            let shell_pid = child.process_id().map(|p| p as i32);
            let dup_fd = crate::pty_tracker::dup_master_fd(&*pair.master);
            match (shell_pid, dup_fd) {
                (Some(pid), Some(fd)) => {
                    let cancel = std::sync::Arc::new(tokio::sync::Notify::new());
                    crate::pty_tracker::spawn(pty_id, pid, fd, cancel.clone(), app.clone());
                    Some(cancel)
                }
                _ => None,
            }
        }
        #[cfg(not(unix))]
        {
            None
        }
    };

    let handle = PtyHandle {
        workspace_id: ws_env.workspace_id,
        writer: Mutex::new(writer),
        master: Mutex::new(pair.master),
        child: Mutex::new(child),
        tracker_cancel,
    };

    // Before the reader starts: a shell that exits at once must find its
    // handle to clean up.
    state.ptys.write().await.insert(pty_id, handle);

    let take_from = app.clone();
    let started = start_reader(
        pty_id,
        reader,
        typing,
        on_output.0,
        move |event| {
            let _ = match event {
                PtyEvent::Output(payload) => app.emit("pty-output", &payload),
                PtyEvent::Exit(payload) => app.emit("pty-exit", &payload),
            };
        },
        move || {
            let state = take_from.state::<AppState>();
            state.ptys.blocking_write().remove(&pty_id)
        },
    );
    if let Err(e) = started {
        let handle = state.ptys.write().await.remove(&pty_id);
        if let Some(handle) = handle {
            close_handle(handle).await;
        }
        return Err(format!("Failed to read the terminal: {e}"));
    }

    Ok(pty_id)
}

enum PtyEvent {
    Output(PtyOutputPayload),
    Exit(PtyExitPayload),
}

/// Forward the terminal's output, then clean up and report its exit.
/// `take_handle` removes the terminal from the app's table; `None` when
/// `close_pty` already did and does the cleanup itself.
fn start_reader(
    pty_id: u64,
    reader: Box<dyn std::io::Read + Send>,
    typing: Typing,
    on_output: Option<OutputChannel>,
    emit: impl Fn(PtyEvent) + Clone + Send + 'static,
    take_handle: impl FnOnce() -> Option<PtyHandle> + Send + 'static,
) -> std::io::Result<()> {
    let exit_emit = emit.clone();
    let exit_channel = on_output.clone();
    let mut offset = 0u64;
    owlroom::claude_sessions::spawn_reader(
        reader,
        typing,
        move |data| match &on_output {
            Some(channel) => {
                offset += data.len() as u64;
                pty_frame::send(channel, pty_frame::data(offset, &data));
            }
            None => emit(PtyEvent::Output(PtyOutputPayload { pty_id, data })),
        },
        move || {
            // If the app is shutting down, this EOF was caused by our own
            // subprocess cleanup; do not let the frontend mistake it for a
            // natural shell exit and delete the persisted terminal tab.
            if crate::state::APP_SHUTTING_DOWN.load(Ordering::SeqCst) {
                return;
            }
            let code = take_handle().and_then(|handle| reap(handle, EXIT_GRACE));
            // Notify the frontend so it can tear down the pane and tab. The
            // user typing `exit` is the common case. The event goes out for
            // every terminal, the frame also to the one that shows it.
            if let Some(channel) = &exit_channel {
                pty_frame::send(channel, pty_frame::exit(code));
            }
            exit_emit(PtyEvent::Exit(PtyExitPayload { pty_id, code }));
        },
    )
}

/// How long a shell that closed its terminal may take to exit.
const EXIT_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// Collect the exit code of a shell whose terminal has closed, so it does not
/// stay behind as a zombie. One that is still running after `grace` can no
/// longer be reached from anywhere and is killed.
fn reap(handle: PtyHandle, grace: std::time::Duration) -> Option<i64> {
    if let Some(cancel) = &handle.tracker_cancel {
        cancel.notify_one();
    }
    let mut child = handle.child.into_inner().ok()?;
    let deadline = std::time::Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(i64::from(status.exit_code())),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

#[tauri::command]
pub async fn write_pty(
    pty_id: u64,
    data: Vec<u8>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let ptys = state.ptys.read().await;
    let handle = ptys.get(&pty_id).ok_or("PTY not found")?;

    let mut writer = handle
        .writer
        .lock()
        .map_err(|e| format!("Lock error: {e}"))?;

    writer
        .write_all(&data)
        .map_err(|e| format!("Write failed: {e}"))?;

    Ok(())
}

#[tauri::command]
pub async fn resize_pty(
    pty_id: u64,
    cols: u16,
    rows: u16,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let ptys = state.ptys.read().await;
    let handle = ptys.get(&pty_id).ok_or("PTY not found")?;

    let master = handle
        .master
        .lock()
        .map_err(|e| format!("Lock error: {e}"))?;

    master
        .resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("Resize failed: {e}"))
}

/// Interrupt the foreground process group of a PTY — the same effect as the
/// user pressing Ctrl+C in the terminal, invoked from outside the terminal
/// (e.g. the sidebar's running-commands list).
///
/// On Unix, we read the foreground PGID from the master FD via `tcgetpgrp`
/// and send `SIGINT` to that group. This bypasses TTY line discipline, so it
/// works even for programs that put the terminal in raw mode (TUIs/editors).
///
/// On Windows there are no POSIX process groups, so we fall back to writing
/// `\x03` (ETX) into the PTY. That delivers SIGINT-equivalent only when the
/// child has line discipline enabled, but covers the common shell case.
#[tauri::command]
pub async fn interrupt_pty_foreground(
    pty_id: u64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let ptys = state.ptys.read().await;
    let handle = ptys.get(&pty_id).ok_or("PTY not found")?;

    #[cfg(unix)]
    {
        let pgrp = {
            let master = handle
                .master
                .lock()
                .map_err(|e| format!("Lock error: {e}"))?;
            let raw = master
                .as_raw_fd()
                .ok_or("Master PTY does not expose a raw FD")?;
            unsafe { libc::tcgetpgrp(raw) }
        };
        // No foreground group (e.g. shell exited or backgrounded the
        // command) — treat as a no-op rather than an error so the UI
        // doesn't surface noise when the user clicks stale entries.
        if pgrp <= 0 {
            return Ok(());
        }
        // SAFETY: `kill(-pgrp, SIGINT)` is the standard POSIX way to deliver
        // SIGINT to every process in the group.
        let r = unsafe { libc::kill(-pgrp, libc::SIGINT) };
        if r == 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        // ESRCH means the group exited between our `tcgetpgrp` and `kill` —
        // race with normal termination, not a failure the user should see.
        if err.raw_os_error() == Some(libc::ESRCH) {
            return Ok(());
        }
        Err(format!("Failed to interrupt PTY foreground group: {err}"))
    }

    #[cfg(not(unix))]
    {
        use std::io::Write;
        let mut writer = handle
            .writer
            .lock()
            .map_err(|e| format!("Lock error: {e}"))?;
        writer
            .write_all(&[0x03])
            .map_err(|e| format!("Write failed: {e}"))?;
        Ok(())
    }
}

#[tauri::command]
pub async fn close_pty(pty_id: u64, state: State<'_, AppState>) -> Result<(), String> {
    // Pull the handle out under the write lock, then release it before doing
    // any blocking work (subtree walk, signals, the 100ms grace sleep).
    // Otherwise other PTY operations (spawn / write / resize / close) on
    // unrelated PTYs serialize behind this one for ~100ms.
    let handle = {
        let mut ptys = state.ptys.write().await;
        ptys.remove(&pty_id)
    };

    if let Some(handle) = handle {
        close_handle(handle).await;
    }
    Ok(())
}

/// Close every terminal of a workspace. The reader of each one tells the
/// frontend, which removes its tab.
pub(crate) async fn close_workspace_ptys(workspace_id: &str, state: &AppState) {
    let handles: Vec<PtyHandle> = {
        let mut ptys = state.ptys.write().await;
        let ids: Vec<u64> = ptys
            .iter()
            .filter(|(_, handle)| handle.workspace_id == workspace_id)
            .map(|(id, _)| *id)
            .collect();
        ids.iter().filter_map(|id| ptys.remove(id)).collect()
    };
    for handle in handles {
        close_handle(handle).await;
    }
}

async fn close_handle(handle: PtyHandle) {
    // Wake the tracker first so it drops its duplicated master FD before
    // the handle (and the original master) goes out of scope.
    if let Some(cancel) = &handle.tracker_cancel {
        cancel.notify_one();
    }
    if let Ok(mut child) = handle.child.into_inner() {
        // Walk the shell's subtree and kill every descendant before the
        // shell itself, so cargo-watch-style grandchildren don't survive
        // by being orphaned to launchd / the Windows desktop. 100 ms
        // grace for graceful exit. On Unix the walk shells out to `ps`;
        // on Windows it shells out to `taskkill /T` and uses
        // `std::thread::sleep` for the grace window — wrap in
        // spawn_blocking so we don't block a tokio worker for the
        // duration either way.
        if let Some(pid) = child.process_id() {
            let _ = tokio::task::spawn_blocking(move || {
                crate::subprocess_cleanup::kill_processes_with_descendants(&[pid as i32], 100);
            })
            .await;
        }
        // Belt-and-suspenders: portable-pty's kill (SIGKILL on Unix,
        // TerminateProcess on Windows) ensures the shell is gone if the
        // subtree walk didn't catch it. Then `wait()` to reap so we
        // don't leave a zombie. Both calls are blocking — wrap in
        // spawn_blocking for the same reason as above.
        let _ = tokio::task::spawn_blocking(move || {
            let _ = child.kill();
            let _ = child.wait();
        })
        .await;
    }
}

// ---------------------------------------------------------------------------
// Smoke tests
//
// The Tauri-wrapped `spawn_pty` / `write_pty` / `close_pty` commands require
// an `AppHandle` and `State<AppState>` which are awkward to wire up in unit
// tests. These tests exercise the exact `portable_pty` integration used by
// `spawn_pty` (open master/slave, spawn_command, try_clone_reader,
// take_writer, kill child) against `/bin/sh`, so a regression in the PTY
// bring-up path gets caught in CI even without a full Tauri harness.
// ---------------------------------------------------------------------------
#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::{PtyEvent, PtyHandle, start_reader};
    use owlroom::claude_sessions::Typing;
    use portable_pty::{CommandBuilder, PtySize, native_pty_system};
    use std::io::Read;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// Spawn a short-lived `sh -c <script>` in a PTY, using the same
    /// `configure_pty_env` helper as production code. Returns the master,
    /// child, and a reader for the PTY output.
    fn open_sh(
        script: &str,
    ) -> (
        Box<dyn portable_pty::MasterPty + Send>,
        Box<dyn portable_pty::Child + Send>,
        Box<dyn Read + Send>,
    ) {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("openpty should succeed");

        let mut cmd = CommandBuilder::new("/bin/sh");
        cmd.args(["-c", script]);
        super::configure_pty_env(&mut cmd);

        let child = pair
            .slave
            .spawn_command(cmd)
            .expect("spawn_command should succeed");

        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .expect("try_clone_reader should succeed");

        (pair.master, child, reader)
    }

    /// A shell that exits on its own: its output arrives as raw frames, its
    /// handle leaves the table, the process is reaped and the exit code is
    /// reported.
    #[test]
    fn a_shell_that_exits_is_removed_reaped_and_reported() {
        let (master, child, reader) = open_sh("printf bye; exit 3");
        let pid = child.process_id().unwrap();
        let (writer, typing) = Typing::of(master.take_writer().unwrap());
        let handle = PtyHandle {
            workspace_id: "w1".into(),
            writer: Mutex::new(writer),
            master: Mutex::new(master),
            child: Mutex::new(child),
            tracker_cancel: None,
        };
        let table = std::sync::Arc::new(Mutex::new(Some(handle)));
        let taken = table.clone();
        let (channel, frames) = crate::pty_frame::tests::recording_channel();
        let (tx, rx) = std::sync::mpsc::channel();
        start_reader(
            5,
            reader,
            typing,
            Some(channel),
            move |event| {
                if let PtyEvent::Exit(payload) = event {
                    tx.send(payload.code).unwrap();
                }
            },
            move || taken.lock().unwrap().take(),
        )
        .unwrap();

        assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(Some(3)));
        assert!(table.lock().unwrap().is_none());
        // SAFETY: existence check. ESRCH: not even a zombie is left.
        assert_ne!(unsafe { libc::kill(pid as i32, 0) }, 0);
        let frames = frames.lock().unwrap();
        let printed: Vec<u8> = frames
            .iter()
            .filter(|f| f[0] == 0)
            .flat_map(|f| f[9..].to_vec())
            .collect();
        assert_eq!(printed, b"bye");
        assert_eq!(frames.last().unwrap(), &crate::pty_frame::exit(Some(3)));
    }

    /// Without a channel the output still goes out as events.
    #[test]
    fn output_without_a_channel_is_an_event() {
        let (_master, _child, reader) = open_sh("printf hello");
        let (_, typing) = Typing::of(Box::new(std::io::sink()));
        let (tx, rx) = std::sync::mpsc::channel();
        start_reader(
            6,
            reader,
            typing,
            None,
            move |event| {
                let _ = tx.send(match event {
                    PtyEvent::Output(p) => Some((p.pty_id, p.data)),
                    PtyEvent::Exit(_) => None,
                });
            },
            || None,
        )
        .unwrap();
        let mut got = Vec::new();
        while let Some((id, data)) = rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            assert_eq!(id, 6);
            got.extend(data);
        }
        assert_eq!(got, b"hello");
    }

    /// Drain the reader with a wall-clock deadline so the test cannot hang
    /// even if the PTY somehow stays open forever.
    fn read_with_deadline(mut reader: Box<dyn Read + Send>, deadline: Duration) -> Vec<u8> {
        let end = Instant::now() + deadline;
        let mut out = Vec::with_capacity(64);
        let mut buf = [0u8; 256];
        while Instant::now() < end {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(_) => break,
            }
        }
        out
    }

    #[test]
    fn pty_spawn_emits_expected_output() {
        let (master, mut child, reader) = open_sh("printf owlroom-pty-ok");

        // Read until the child prints its payload and closes the PTY.
        let bytes = read_with_deadline(reader, Duration::from_secs(5));

        // The child exits on its own; make sure we reap it rather than leave
        // a zombie hanging around.
        let _ = child.wait();
        drop(master);

        let s = String::from_utf8_lossy(&bytes);
        assert!(
            s.contains("owlroom-pty-ok"),
            "expected PTY output to contain marker, got: {s:?}"
        );
    }

    #[test]
    fn pty_child_kill_terminates_process() {
        // Spawn a shell that would run indefinitely, then kill it the same
        // way `close_pty` does (`child.kill()` on the boxed portable_pty
        // Child). Verifies the kill path works against a live PTY child.
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("openpty should succeed");

        let mut cmd = CommandBuilder::new("/bin/sh");
        cmd.args(["-c", "sleep 30"]);

        let mut child = pair
            .slave
            .spawn_command(cmd)
            .expect("spawn_command should succeed");
        drop(pair.slave);

        let pid = child
            .process_id()
            .expect("child should expose a pid on unix");

        // SAFETY: kill(pid, 0) is a standard existence check.
        let alive_before = unsafe { libc::kill(pid as i32, 0) == 0 };
        assert!(alive_before, "child should be alive before kill");

        child.kill().expect("kill should succeed");
        let _ = child.wait();

        // Give the OS a moment to update the process table.
        std::thread::sleep(Duration::from_millis(50));
        let alive_after = unsafe { libc::kill(pid as i32, 0) == 0 };
        assert!(!alive_after, "child should be dead after kill");
    }

    /// Exercises the same SIGINT-to-foreground-PGID path that
    /// `interrupt_pty_foreground` uses: read `tcgetpgrp(master_fd)` and
    /// `kill(-pgrp, SIGINT)`. Verifies that a sleeping child running in
    /// the PTY's foreground group gets interrupted from outside the TTY.
    #[test]
    fn pty_interrupts_foreground_via_sigint_to_pgid() {
        // The shell traps SIGINT and exits with a marker code (42). If
        // the SIGINT is never delivered, `sleep 30` keeps the child
        // alive — the wait deadline below catches that case so the
        // test fails fast instead of dragging out for 30 seconds.
        let (master, mut child, _reader) = open_sh("trap 'exit 42' INT; sleep 30");

        // Briefly let the child install the trap and start sleeping.
        std::thread::sleep(Duration::from_millis(150));

        let raw_fd = master
            .as_raw_fd()
            .expect("master PTY should expose a raw fd");
        let pgrp = unsafe { libc::tcgetpgrp(raw_fd) };
        assert!(pgrp > 0, "tcgetpgrp should report a foreground pgid");

        // SAFETY: kill(-pgrp, SIGINT) is the POSIX-defined way to deliver
        // SIGINT to every process in the group identified by `pgrp`.
        let start = Instant::now();
        let r = unsafe { libc::kill(-pgrp, libc::SIGINT) };
        assert_eq!(r, 0, "kill(-pgrp, SIGINT) should succeed");

        // Poll `try_wait` with a short deadline — if SIGINT was actually
        // delivered, the trap runs and the child exits in tens of ms.
        // A broken signal path would let the child sleep its full 30s,
        // which we want to catch as a failure here, not let it slide.
        let deadline = Duration::from_secs(3);
        let status = loop {
            match child.try_wait().expect("try_wait should not fail") {
                Some(status) => break status,
                None => {
                    if start.elapsed() > deadline {
                        // Don't leave the child running past the test —
                        // kill it and reap before failing.
                        let _ = child.kill();
                        let _ = child.wait();
                        drop(master);
                        panic!(
                            "child did not exit within {deadline:?} after SIGINT — \
                             the kill(-pgrp, SIGINT) path is not reaching the foreground group"
                        );
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        };
        drop(master);

        // The shell ran our SIGINT trap (`exit 42`) — not just any exit.
        // This rules out the case where the child died for an unrelated
        // reason (e.g. PTY teardown) and still happened to exit fast.
        assert_eq!(
            status.exit_code(),
            42,
            "shell should have run the SIGINT trap (exit 42), got: {status:?}"
        );
    }

    /// Verifies that `configure_pty_env` (the shared helper used by
    /// `spawn_pty`) sets `TERM=xterm-256color` in the child environment.
    #[test]
    fn pty_sets_term_env_variable() {
        let (master, mut child, reader) = open_sh("printf \"TERM=%s\" \"$TERM\"");

        let bytes = read_with_deadline(reader, Duration::from_secs(5));
        let _ = child.wait();
        drop(master);

        let s = String::from_utf8_lossy(&bytes);
        assert!(
            s.contains("TERM=xterm-256color"),
            "expected TERM=xterm-256color in PTY output, got: {s:?}"
        );
    }
}
