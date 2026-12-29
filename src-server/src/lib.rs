pub mod auth;
pub mod claude_host;
mod connection;
mod files;
pub mod handler;
pub mod host;
mod limits;
mod liveness;
pub mod mdns;
mod outgoing;
mod private_file;
mod saving;
pub mod snapshot;
pub mod tls;
pub mod ws;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::auth::ServerConfig;
pub use crate::host::{RpcHost, StandaloneHost};
pub use crate::liveness::Liveness;
use crate::saving::Saving;
use owlroom::model::Person;

/// Revocation notices buffered per connection. A connection that lags
/// re-checks its token against the config instead.
const REVOCATION_CHANNEL_CAPACITY: usize = 64;

/// Connections that have not said who they are yet. One more takes the place
/// of the one that waits longest, so that whoever says it at once gets in,
/// however many others say nothing. A whole office may do so at once, also
/// from one address.
const MAX_STRANGERS: usize = 128;

/// After the machine has no room for another connection.
const ACCEPT_PAUSE: Duration = Duration::from_millis(250);

/// How long to wait after `accept` failed. When that is over because the
/// client is gone, the next one need not wait.
fn pause_after(error: &std::io::Error) -> Option<Duration> {
    use std::io::ErrorKind::{ConnectionAborted, ConnectionRefused, ConnectionReset, Interrupted};
    let is_over = [
        ConnectionAborted,
        ConnectionRefused,
        ConnectionReset,
        Interrupted,
    ]
    .contains(&error.kind());
    (!is_over).then_some(ACCEPT_PAUSE)
}

/// Default WebSocket port for owlroom-server.
pub const DEFAULT_PORT: u16 = 7683;

/// Options for running the embedded server.
pub struct ServerOptions {
    pub port: u16,
    pub bind: String,
    pub name: Option<String>,
    pub no_mdns: bool,
    pub config_path: Option<PathBuf>,
    /// Where `cert.pem` / `key.pem` live. Defaults to [`config_dir`].
    pub tls_dir: Option<PathBuf>,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            bind: "0.0.0.0".to_string(),
            name: None,
            no_mdns: false,
            config_path: None,
            tls_dir: None,
        }
    }
}

pub fn config_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    owlroom::old_names::server_config_dir_in(&base)
}

pub fn default_config_path() -> PathBuf {
    config_dir().join("server.toml")
}

pub fn db_path() -> PathBuf {
    owlroom::path::db_path()
}

/// A running server's public details plus the means to stop it.
pub struct ServerHandle {
    /// `owlroom://host:port/pairing-token` for pairing new clients.
    pub connection_string: String,
    /// SHA-256 hex of the TLS certificate (what clients pin).
    pub cert_fingerprint: String,
    pub server_name: String,
    pub bind: String,
    pub port: u16,
    people: People,
    shutdown: tokio::sync::watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl ServerHandle {
    /// Stop accepting connections, close every established one, and drop
    /// the mDNS advertisement. Idempotent.
    pub fn stop(&mut self) {
        let _ = self.shutdown.send(true);
    }

    /// For [`People::call`] without holding on to the server.
    pub fn people(&self) -> People {
        self.people.clone()
    }

    /// [`Self::stop`], then wait until the listener is closed and every
    /// connection task has ended. After this returns the port can be bound
    /// again and no connection can still save the pairing config.
    pub async fn stop_and_wait(&mut self) {
        self.stop();
        if !self.task.is_finished() {
            let _ = (&mut self.task).await;
        }
    }

    /// Wait for the accept loop to end (it only ends on [`Self::stop`] or a
    /// listener error).
    pub async fn wait(self) {
        let _ = self.task.await;
    }
}

/// The people who paired with a running server.
#[derive(Clone)]
pub struct People {
    config: Arc<tokio::sync::Mutex<ServerConfig>>,
    /// The last connection writes the list down and then lets go of it.
    saving: std::sync::Weak<Saving>,
    host: std::sync::Weak<dyn RpcHost>,
}

impl People {
    /// The host calls whoever came through `pairing` so, until they change it
    /// themselves. Without a name they have their own again.
    pub async fn call(&self, pairing: &str, now: &Person) -> Result<Person, String> {
        let gone = || "Sharing is off".to_string();
        let (saving, host) = (self.saving.upgrade(), self.host.upgrade());
        let (saving, host) = saving.zip(host).ok_or_else(gone)?;
        let now = self.config.lock().await.call(pairing, now);
        let now = now.ok_or("They are no longer paired with this machine")?;
        saving.soon();
        Ok(host.person_renamed(pairing, &now).unwrap_or(now))
    }
}

/// Bind the WSS listener, start mDNS, and serve `host` in a background task.
/// Returns once the listener is bound, so a returned handle is always
/// accepting connections.
pub async fn start(options: ServerOptions, host: Arc<dyn RpcHost>) -> Result<ServerHandle, String> {
    start_with(options, host, Liveness::default()).await
}

/// [`start`] with explicit [`Liveness`] limits.
pub async fn start_with(
    options: ServerOptions,
    host: Arc<dyn RpcHost>,
    liveness: Liveness,
) -> Result<ServerHandle, String> {
    // Install the default crypto provider for rustls. When both `aws-lc-rs` and
    // `ring` features are active (e.g. embedded in the Tauri binary where
    // tauri-plugin-updater pulls in ring), rustls cannot auto-detect and panics.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let config_path = options.config_path.unwrap_or_else(default_config_path);

    // Load or create config, applying overrides.
    let mut config = ServerConfig::load_or_create(&config_path).map_err(|e| e.to_string())?;
    config.server.port = options.port;
    config.server.bind = options.bind.clone();
    if let Some(ref name) = options.name {
        config.server.name = name.clone();
    }
    config.save(&config_path).map_err(|e| e.to_string())?;

    // Load or generate TLS certificate.
    let tls_dir = options.tls_dir.clone().unwrap_or_else(config_dir);
    let tls_config = tls::load_or_generate_tls(&tls_dir).map_err(|e| e.to_string())?;
    let fingerprint = tls::cert_fingerprint(&tls_dir).map_err(|e| e.to_string())?;

    // Wrap config in shared state so all connections see session mutations.
    let pairing_token = config.auth.pairing_token.clone();
    let server_name = config.server.name.clone();
    let expected = config.expected();
    let config = Arc::new(tokio::sync::Mutex::new(config));
    let (saving, saved) = Saving::start(Arc::clone(&config), config_path);

    let addr: std::net::SocketAddr = format!("{}:{}", options.bind, options.port)
        .parse()
        .map_err(|e| format!("invalid bind address: {e}"))?;
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|e| format!("failed to bind {addr}: {e}"))?;
    // Report the bound port, which differs from the requested one when the
    // caller asked for port 0.
    let port = listener
        .local_addr()
        .map(|a| a.port())
        .unwrap_or(options.port);
    let acceptor = tokio_rustls::TlsAcceptor::from(tls_config);

    let mdns = if options.no_mdns {
        None
    } else {
        let short_fp = &fingerprint[..fingerprint.len().min(16)];
        match mdns::advertise(&server_name, port, short_fp) {
            Ok(daemon) => Some(daemon),
            Err(e) => {
                // Pairing by connection string still works without mDNS.
                tracing::warn!(target: "owlroom::ws", error = %e, "mDNS advertisement failed");
                None
            }
        }
    };

    let hostname = gethostname::gethostname().to_string_lossy().to_string();
    let connection_string = format!("owlroom://{}:{}/{}", hostname, port, pairing_token);

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let events = outgoing::channel();
    let sources = [Some(host.subscribe()), host.team_events()];
    let passing = sources.into_iter().flatten();
    host.expect_people(expected);
    let room = Arc::clone(&host);
    let passing: Vec<_> = passing
        .map(|source| tokio::spawn(outgoing::pass_on(source, events.clone())))
        .collect();
    let saving = Arc::new(saving);
    let people = People {
        config: Arc::clone(&config),
        saving: Arc::downgrade(&saving),
        host: Arc::downgrade(&host),
    };
    let ctx = ws::ConnectionContext {
        host,
        events,
        config,
        saving,
        revocations: tokio::sync::broadcast::channel(REVOCATION_CHANNEL_CAPACITY).0,
        shutdown: shutdown_rx.clone(),
        liveness,
    };
    let mut accept_shutdown = shutdown_rx;
    let task = tokio::spawn(async move {
        // Owned here so stopping waits for every connection, including ones
        // still handshaking or authenticating, not just the listener.
        let mut connections = tokio::task::JoinSet::new();
        // One for each connection, closed once it is authenticated or over.
        let mut strangers: VecDeque<oneshot::Sender<()>> = VecDeque::new();
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                // Reap finished connections so the set doesn't grow forever.
                Some(_) = connections.join_next(), if !connections.is_empty() => continue,
                _ = async { accept_shutdown.wait_for(|stop| *stop).await.is_ok() } => break,
            };
            let (stream, peer_addr) = match accepted {
                Ok(pair) => pair,
                Err(e) => {
                    tracing::warn!(target: "owlroom::ws", error = %e, "accept failed");
                    if let Some(pause) = pause_after(&e) {
                        tokio::time::sleep(pause).await;
                    }
                    continue;
                }
            };
            // Terminal output comes in many small packets; send each one at once.
            let _ = stream.set_nodelay(true);
            strangers.retain(|stranger| !stranger.is_closed());
            if strangers.len() >= MAX_STRANGERS {
                // Dropped, which its connection notices.
                strangers.pop_front();
            }
            let (waits, replaced) = oneshot::channel();
            strangers.push_back(waits);
            connections.spawn(ws::handle_connection(
                ctx.clone(),
                acceptor.clone(),
                stream,
                peer_addr,
                replaced,
            ));
        }
        drop(listener);
        while connections.join_next().await.is_some() {}
        room.room_closed();
        // The last one that can ask for it.
        drop(ctx);
        let _ = saved.await;
        passing.iter().for_each(tokio::task::JoinHandle::abort);
        if let Some(daemon) = mdns {
            let _ = daemon.shutdown();
        }
        tracing::info!(target: "owlroom::ws", "server stopped");
    });

    Ok(ServerHandle {
        connection_string,
        cert_fingerprint: fingerprint,
        server_name,
        bind: options.bind,
        port,
        people,
        shutdown: shutdown_tx,
        task,
    })
}

/// Build the standalone host: the server's own DB-backed state, plugin
/// registry, and shell-env capture.
pub fn standalone_host() -> Arc<StandaloneHost> {
    let db_path = db_path();
    let _ = owlroom::db::Database::open(&db_path);

    // Capture the user's interactive shell env so agents and terminals see
    // the same PATH/toolchains they'd get from a terminal. The desktop app
    // does this at launch; a headless server has to do it itself.
    let shell_env_denylist: Vec<String> = owlroom::db::Database::open(&db_path)
        .ok()
        .and_then(|db| db.get_app_setting("shell_env:denylist").ok().flatten())
        .map(|s| {
            s.lines()
                .map(str::to_string)
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();
    owlroom::env::prewarm_shell_env(shell_env_denylist);

    if let Ok(db) = owlroom::db::Database::open(&db_path) {
        let saved = db.get_app_setting(owlroom::agent::usage_data::SETTING);
        owlroom::agent::usage_data::choose(saved.ok().flatten().as_deref());
    }

    let worktree_base_dir = {
        let default = owlroom::path::owlroom_home().join("workspaces");
        if let Ok(db) = owlroom::db::Database::open(&db_path) {
            db.get_app_setting("worktree_base_dir")
                .ok()
                .flatten()
                .map(PathBuf::from)
                .unwrap_or(default)
        } else {
            default
        }
    };

    // Mirror the Tauri-side plugin bootstrap so remote-launched agents
    // pick up env-provider activation. Seeding bundled plugins is
    // idempotent — if the desktop app has already populated the dir,
    // this is a no-op; if the user is running headless, it makes the
    // standard providers (direnv / mise / dotenv / nix-devshell)
    // available without any manual setup.
    let plugin_dir = owlroom::path::owlroom_home().join("plugins");
    let _ = std::fs::create_dir_all(&plugin_dir);
    for warning in owlroom::plugin_runtime::seed::seed_bundled_plugins(&plugin_dir) {
        tracing::warn!(target: "owlroom::plugin", "{}", warning);
    }
    let plugins = owlroom::plugin_runtime::PluginRegistry::discover(&plugin_dir);
    tracing::info!(
        target: "owlroom::plugin",
        count = plugins.plugins.len(),
        plugins = %plugins
            .plugins
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .join(", "),
        "plugins discovered"
    );

    // Hydrate enable/disable + setting overrides from app_settings,
    // matching the Tauri binary's startup behavior. Failures are
    // non-fatal: the registry just runs with manifest defaults.
    if let Ok(db) = owlroom::db::Database::open(&db_path) {
        hydrate_plugin_registry_from_db(&plugins, &db);
    }

    let state = Arc::new(ws::ServerState::new_with_plugins(
        db_path,
        worktree_base_dir,
        plugins,
    ));
    // Now, so that what was made private is so before anybody connects.
    claude_host::sessions(&state);
    Arc::new(StandaloneHost { state })
}

/// How long stopping waits for connections to close.
const CLOSE_WAIT: Duration = Duration::from_secs(5);

/// Run the standalone owlroom-server until it is told to stop. The Claude
/// sessions end with it.
///
/// Prints the connection string to stdout once the listener is bound.
pub async fn run(options: ServerOptions) -> Result<(), Box<dyn std::error::Error>> {
    let no_mdns = options.no_mdns;
    let _kept_open = owlroom::db::Database::keep_open(&db_path());
    let host = standalone_host();
    let mut handle = start(options, host.clone()).await?;

    if !no_mdns {
        println!("mDNS: advertising as _owlroom._tcp on port {}", handle.port);
    }
    println!(
        "owlroom-server v{} listening on wss://{}:{}",
        env!("CARGO_PKG_VERSION"),
        handle.bind,
        handle.port,
    );
    println!("Name: {}", handle.server_name);
    println!();
    println!("Connection string (paste into Owlroom):");
    println!("  {}", handle.connection_string);
    println!();
    println!("Certificate fingerprint: {}", handle.cert_fingerprint);
    println!();
    println!("Ready for connections.\n");

    tokio::select! {
        _ = &mut handle.task => {}
        _ = stop_requested() => {}
    }
    let _ = tokio::time::timeout(CLOSE_WAIT, handle.stop_and_wait()).await;
    host.state.claude.sessions().stop_all().await;
    Ok(())
}

/// Ctrl-C, or the signal of a service manager.
async fn stop_requested() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

fn hydrate_plugin_registry_from_db(
    plugins: &owlroom::plugin_runtime::PluginRegistry,
    db: &owlroom::db::Database,
) {
    if let Ok(entries) = db.list_app_settings_with_prefix("plugin:") {
        for (key, value) in entries {
            let rest = &key["plugin:".len()..];
            if let Some((plugin_name, tail)) = rest.split_once(':') {
                if tail == "enabled" && value == "false" {
                    plugins.set_disabled(plugin_name, true);
                } else if let Some(setting_key) = tail.strip_prefix("setting:")
                    && let Ok(json_value) = serde_json::from_str::<serde_json::Value>(&value)
                {
                    plugins.set_setting(plugin_name, setting_key, Some(json_value));
                }
            }
        }
    }

    if let Ok(entries) = db.list_app_settings_with_prefix("repo:") {
        for (key, value) in entries {
            let rest = &key["repo:".len()..];
            let Some((repo_id, tail)) = rest.split_once(':') else {
                continue;
            };
            let Some(rest) = tail.strip_prefix("plugin:") else {
                continue;
            };
            let Some((plugin_name, tail)) = rest.split_once(':') else {
                continue;
            };
            if let Some(setting_key) = tail.strip_prefix("setting:")
                && let Ok(json_value) = serde_json::from_str::<serde_json::Value>(&value)
            {
                plugins.set_repo_setting(repo_id, plugin_name, setting_key, Some(json_value));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Otherwise it fails again at once, and takes a whole processor.
    #[test]
    fn a_full_machine_is_not_asked_again_at_once() {
        #[cfg(unix)]
        assert!(pause_after(&std::io::Error::from_raw_os_error(24)).is_some());
        assert!(pause_after(&std::io::ErrorKind::OutOfMemory.into()).is_some());
        assert!(pause_after(&std::io::ErrorKind::ConnectionAborted.into()).is_none());
    }

    fn write_settings_plugin(dir: &std::path::Path) {
        let plugin_dir = dir.join("env-settings");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(
            plugin_dir.join("plugin.json"),
            r#"{
                "name": "env-settings",
                "display_name": "Settings fixture",
                "version": "1.0.0",
                "description": "test-only env-provider",
                "kind": "env-provider",
                "operations": ["detect", "export"]
            }"#,
        )
        .unwrap();
        std::fs::write(
            plugin_dir.join("init.lua"),
            r#"
            local M = {}
            function M.detect() return true end
            function M.export() return { env = {}, watched = {} } end
            return M
            "#,
        )
        .unwrap();
    }

    #[test]
    fn hydrate_plugin_registry_loads_global_and_per_repo_settings() {
        let plugin_root = tempfile::tempdir().unwrap();
        write_settings_plugin(plugin_root.path());
        let plugins = owlroom::plugin_runtime::PluginRegistry::discover(plugin_root.path());

        let db_root = tempfile::tempdir().unwrap();
        let db = owlroom::db::Database::open(&db_root.path().join("test.db")).unwrap();
        db.set_app_setting("plugin:env-settings:enabled", "false")
            .unwrap();
        db.set_app_setting("plugin:env-settings:setting:mode", "\"global\"")
            .unwrap();
        db.set_app_setting("repo:repo-a:plugin:env-settings:setting:mode", "\"repo-a\"")
            .unwrap();
        db.set_app_setting(
            "repo:repo-a:plugin:env-settings:setting:extra",
            "{\"ok\":true}",
        )
        .unwrap();

        hydrate_plugin_registry_from_db(&plugins, &db);

        assert!(plugins.is_disabled("env-settings"));
        assert_eq!(
            plugins
                .effective_config("env-settings")
                .get("mode")
                .and_then(|v| v.as_str()),
            Some("global")
        );

        let mut ws_info = owlroom::plugin_runtime::host_api::WorkspaceInfo {
            repo_id: Some("repo-a".to_string()),
            ..Default::default()
        };
        let repo_config = plugins.effective_config_for_invocation("env-settings", &ws_info);
        assert_eq!(
            repo_config.get("mode").and_then(|v| v.as_str()),
            Some("repo-a")
        );
        assert_eq!(
            repo_config
                .get("extra")
                .and_then(|v| v.get("ok"))
                .and_then(|v| v.as_bool()),
            Some(true)
        );

        ws_info.repo_id = Some("repo-b".to_string());
        let other_config = plugins.effective_config_for_invocation("env-settings", &ws_info);
        assert_eq!(
            other_config.get("mode").and_then(|v| v.as_str()),
            Some("global")
        );
    }

    #[test]
    fn hydrate_plugin_registry_ignores_malformed_repo_settings() {
        let plugin_root = tempfile::tempdir().unwrap();
        write_settings_plugin(plugin_root.path());
        let plugins = owlroom::plugin_runtime::PluginRegistry::discover(plugin_root.path());

        let db_root = tempfile::tempdir().unwrap();
        let db = owlroom::db::Database::open(&db_root.path().join("test.db")).unwrap();
        db.set_app_setting("repo:repo-a:plugin:env-settings:setting:mode", "not-json")
            .unwrap();
        db.set_app_setting("repo:repo-a:plugin:missing:setting:mode", "\"ignored\"")
            .unwrap();

        hydrate_plugin_registry_from_db(&plugins, &db);

        let ws_info = owlroom::plugin_runtime::host_api::WorkspaceInfo {
            repo_id: Some("repo-a".to_string()),
            ..Default::default()
        };
        let config = plugins.effective_config_for_invocation("env-settings", &ws_info);
        assert!(
            !config.contains_key("mode"),
            "malformed repo setting should not be hydrated"
        );
    }
}

mod child_runs;
pub mod subagents;
