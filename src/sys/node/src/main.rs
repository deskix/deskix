mod bind;
mod config;
mod deploy;
mod secrets;
mod service;
mod telemetry;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use tracing::error;

#[derive(Parser)]
#[command(
    name = "deskix",
    version,
    about = "Deskix fleet management CLI, server, and node service"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the Deskix control plane server
    Serve {
        #[arg(long)]
        listen: Option<String>,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        data_dir: Option<PathBuf>,
        #[arg(long)]
        repo_dir: Option<PathBuf>,
    },
    /// Bind this NixOS machine to a Deskix control plane
    Bind {
        server: String,
        #[arg(long, default_value = "/var/lib/deskix")]
        data_dir: PathBuf,
    },
    /// Run the Deskix node service daemon
    Service {
        #[arg(long, default_value = "/var/lib/deskix")]
        data_dir: PathBuf,
    },
    /// Roll back to the previous local NixOS generation
    Rollback,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                "deskix=info,deskix_server=info,deskix_lib=info,tower_http=info".into()
            }),
        )
        .init();

    let cli = Cli::parse();

    let res = match cli.command {
        Commands::Serve {
            listen,
            db,
            data_dir,
            repo_dir,
        } => run_serve(listen, db, data_dir, repo_dir).await,
        Commands::Bind { server, data_dir } => bind::run_bind(&server, &data_dir).await,
        Commands::Service { data_dir } => service::run_service(&data_dir).await,
        Commands::Rollback => deploy::run_local_rollback().await,
    };

    if let Err(err) = res {
        error!("{err}");
        std::process::exit(1);
    }
}

#[cfg(feature = "server")]
async fn run_serve(
    listen: Option<String>,
    db: Option<String>,
    data_dir: Option<PathBuf>,
    repo_dir: Option<PathBuf>,
) -> Result<(), String> {
    let mut cfg = deskix_server::ServerConfig::from_env()?;
    if let Some(addr_str) = listen {
        cfg.listen_addr = addr_str
            .parse()
            .map_err(|e| format!("invalid --listen address '{addr_str}': {e}"))?;
    }
    if let Some(db_path) = db {
        cfg.db_path = db_path;
    }
    if let Some(dir) = data_dir {
        cfg.data_dir = dir;
    }
    if let Some(dir) = repo_dir {
        cfg.repo_dir = dir;
    }
    deskix_server::run_server(cfg).await
}

#[cfg(not(feature = "server"))]
async fn run_serve(
    _listen: Option<String>,
    _db: Option<String>,
    _data_dir: Option<PathBuf>,
    _repo_dir: Option<PathBuf>,
) -> Result<(), String> {
    Err(
        "deskix serve is not included in the node-only build; install the full 'deskix' package or run 'nix run github:deskix/deskix -- serve'"
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_positional_bind_server() {
        let cli = Cli::try_parse_from(["deskix", "bind", "http://10.0.2.2:8080"]).unwrap();
        match cli.command {
            Commands::Bind { server, data_dir } => {
                assert_eq!(server, "http://10.0.2.2:8080");
                assert_eq!(data_dir, PathBuf::from("/var/lib/deskix"));
            }
            _ => panic!("expected bind command"),
        }

        let cli = Cli::try_parse_from([
            "deskix",
            "bind",
            "10.0.2.2:8080",
            "--data-dir",
            "/tmp/x",
        ])
        .unwrap();
        match cli.command {
            Commands::Bind { server, data_dir } => {
                assert_eq!(server, "10.0.2.2:8080");
                assert_eq!(data_dir, PathBuf::from("/tmp/x"));
            }
            _ => panic!("expected bind command"),
        }
    }

    #[test]
    fn parses_serve_command() {
        let cli = Cli::try_parse_from(["deskix", "serve"]).unwrap();
        match cli.command {
            Commands::Serve {
                listen,
                db,
                data_dir,
                repo_dir,
            } => {
                assert!(listen.is_none());
                assert!(db.is_none());
                assert!(data_dir.is_none());
                assert!(repo_dir.is_none());
            }
            _ => panic!("expected serve command"),
        }

        let cli = Cli::try_parse_from([
            "deskix",
            "serve",
            "--listen",
            "127.0.0.1:9000",
            "--db",
            "/tmp/test.db",
            "--data-dir",
            "/tmp/data",
            "--repo-dir",
            "/tmp/repo",
        ])
        .unwrap();
        match cli.command {
            Commands::Serve {
                listen,
                db,
                data_dir,
                repo_dir,
            } => {
                assert_eq!(listen.as_deref(), Some("127.0.0.1:9000"));
                assert_eq!(db.as_deref(), Some("/tmp/test.db"));
                assert_eq!(data_dir, Some(PathBuf::from("/tmp/data")));
                assert_eq!(repo_dir, Some(PathBuf::from("/tmp/repo")));
            }
            _ => panic!("expected serve command"),
        }
    }
}
