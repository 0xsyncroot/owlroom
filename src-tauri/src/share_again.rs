//! "Share this machine" stays on when the app restarts, such as for a new
//! version, until somebody stops it. Paired machines connect again by
//! themselves.

use owlroom::db::Database;

use crate::state::AppState;

/// In the settings of the app. Only there while the machine is shared.
const SETTING: &str = "share_this_machine";

/// Note for the next start whether this machine is shared.
pub fn remember(state: &AppState, shared: bool) {
    let kept = Database::open(&state.db_path).and_then(|db| match shared {
        true => db.set_app_setting(SETTING, "true"),
        false => db.delete_app_setting(SETTING),
    });
    if let Err(e) = kept {
        tracing::warn!(target: "owlroom::ws", shared, "sharing is not kept for the next start: {e}");
    }
}

#[cfg(feature = "server")]
pub use resume::resume;

#[cfg(feature = "server")]
mod resume {
    use std::future::Future;
    use std::time::Duration;

    use serde::Serialize;
    use tauri::{AppHandle, Emitter, Manager};

    use super::*;
    use crate::commands::remote::{LocalServerInfo, start_local_server};

    /// Sharing began by itself, or could not.
    const CHANGED_EVENT: &str = "local-server-changed";
    /// The app before this one may still hold the port.
    const AGAIN_AFTER: [Duration; 3] = [
        Duration::from_secs(2),
        Duration::from_secs(5),
        Duration::from_secs(10),
    ];

    #[derive(Serialize, Clone)]
    struct Changed {
        running: bool,
        connection_string: Option<String>,
        error: Option<String>,
    }

    /// Share this machine again when it was shared as the app ended. Does not
    /// hold up the start.
    pub fn resume(app: &AppHandle) {
        // A copy of somebody's data must not let the people in who are paired
        // with the real one (`dev.sh --clone`).
        if cfg!(debug_assertions) && std::env::var_os("OWLROOM_DEV_NO_SHARE").is_some() {
            return;
        }
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let wanted = || was_shared(&app.state::<AppState>());
            let start = || start_local_server(app.clone(), app.state());
            let Some(begun) = begin(wanted, start, &AGAIN_AFTER).await else {
                return;
            };
            let changed = match begun {
                Ok(info) => Changed {
                    running: info.running,
                    connection_string: info.connection_string,
                    error: None,
                },
                Err(e) => {
                    tracing::error!(target: "owlroom::ws", "this machine is not shared again: {e}");
                    Changed {
                        running: false,
                        connection_string: None,
                        error: Some(e),
                    }
                }
            };
            let _ = app.emit(CHANGED_EVENT, changed);
        });
    }

    fn was_shared(state: &AppState) -> bool {
        let db = Database::open(&state.db_path);
        let setting = db.and_then(|db| db.get_app_setting(SETTING));
        setting.is_ok_and(|value| value.is_some())
    }

    /// `None` when nobody wants it, or not any more.
    async fn begin<F>(
        wanted: impl Fn() -> bool,
        start: impl Fn() -> F,
        again_after: &[Duration],
    ) -> Option<Result<LocalServerInfo, String>>
    where
        F: Future<Output = Result<LocalServerInfo, String>>,
    {
        let mut waits = again_after.iter();
        while wanted() {
            let begun = start().await;
            match waits.next() {
                Some(wait) if begun.is_err() => tokio::time::sleep(*wait).await,
                _ => return Some(begun),
            }
        }
        None
    }

    #[cfg(test)]
    mod tests {
        use std::cell::Cell;

        use super::*;

        /// Starts `fails` times in vain. Returns what came of it and how often
        /// it was tried.
        async fn after(fails: usize, wanted: impl Fn(usize) -> bool) -> (Option<bool>, usize) {
            let tries = Cell::new(0);
            let start = || {
                tries.set(tries.get() + 1);
                let fails = tries.get() <= fails;
                async move {
                    if fails {
                        return Err("the port is in use".to_string());
                    }
                    Ok(LocalServerInfo {
                        running: true,
                        connection_string: Some("owlroom://here".into()),
                    })
                }
            };
            let begun = begin(|| wanted(tries.get()), start, &[Duration::ZERO; 3]).await;
            (begun.map(|begun| begun.is_ok()), tries.get())
        }

        #[tokio::test]
        async fn it_is_shared_again_only_when_it_was_and_as_soon_as_the_port_is_free() {
            assert_eq!(after(0, |_| false).await, (None, 0));
            assert_eq!(after(0, |_| true).await, (Some(true), 1));
            assert_eq!(after(2, |_| true).await, (Some(true), 3));
            assert_eq!(after(9, |_| true).await, (Some(false), 4), "it gives up");
            // Somebody stopped it in between.
            assert_eq!(after(9, |tries| tries < 2).await, (None, 2));
        }
    }
}
