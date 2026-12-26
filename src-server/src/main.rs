use std::path::PathBuf;

use clap::{Parser, Subcommand};

use owlroom_server::auth::ServerConfig;
use owlroom_server::{DEFAULT_PORT, ServerOptions, default_config_path};

#[derive(Parser)]
#[command(
    name = "owlroom-server",
    version,
    about = "Headless Owlroom backend for remote access"
)]
struct Cli {
    /// WebSocket port.
    #[arg(long, default_value_t = DEFAULT_PORT)]
    port: u16,

    /// Bind address.
    #[arg(long, default_value = "0.0.0.0")]
    bind: String,

    /// Display name for this server.
    #[arg(long)]
    name: Option<String>,

    /// Disable mDNS advertisement.
    #[arg(long)]
    no_mdns: bool,

    /// Config file path.
    #[arg(long)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Generate a new pairing token (revokes all sessions).
    RegenerateToken,
    /// Print the connection string for this server.
    ShowConnectionString,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Claude runs this binary to report what a session does.
    if owlroom::claude_sessions::hook::run_if_requested() {
        return Ok(());
    }
    // Or to get the API key that is saved on this machine.
    if let Some(code) = owlroom::claude_sign_in::helper::run_if_requested() {
        std::process::exit(code);
    }
    serve()
}

#[tokio::main]
async fn serve() -> Result<(), Box<dyn std::error::Error>> {
    // Install the shared `tracing` subscriber before any code path emits
    // events. Without this, the conversions in `lib.rs` / `ws.rs` /
    // `handler.rs` (plugin bootstrap warnings, TLS handshake failures,
    // per-connection auth diagnostics) would be dropped on the floor when
    // someone runs the standalone `owlroom-server` binary — only the
    // Tauri-embedded path installed the subscriber before. Held for the
    // life of `main` so the non-blocking file appender flushes pending
    // writes on exit.
    let _log_handle = owlroom::logging::init();

    // Snapshot the launch env before anything mutates it — the shell-env
    // capture diffs against this to forward only what the user's shell
    // init adds (mirrors the desktop app's `main`).
    owlroom::env::set_launch_env_snapshot(
        std::env::vars_os()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                )
            })
            .collect(),
    );

    let cli = Cli::parse();
    let config_path = cli.config.clone().unwrap_or_else(default_config_path);

    match &cli.command {
        Some(Commands::RegenerateToken) => {
            let mut config = ServerConfig::load_or_create(&config_path)?;
            config.regenerate_token();
            config.save(&config_path)?;
            println!("Pairing token regenerated. All existing sessions have been revoked.");
            println!("\nNew connection string:");
            let host = gethostname::gethostname().to_string_lossy().to_string();
            println!(
                "  owlroom://{}:{}/{}",
                host, config.server.port, config.auth.pairing_token
            );
        }
        Some(Commands::ShowConnectionString) => {
            let config = ServerConfig::load_or_create(&config_path)?;
            let host = gethostname::gethostname().to_string_lossy().to_string();
            println!(
                "owlroom://{}:{}/{}",
                host, config.server.port, config.auth.pairing_token
            );
        }
        None => {
            owlroom_server::run(ServerOptions {
                port: cli.port,
                bind: cli.bind,
                name: cli.name,
                no_mdns: cli.no_mdns,
                config_path: cli.config,
                tls_dir: None,
            })
            .await?;
        }
    }

    Ok(())
}
