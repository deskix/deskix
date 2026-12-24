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
#[command(name = "dnode", about = "Deskix node CLI & background service")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Bind this NixOS machine to a Deskix control plane
    Bind {
        server: String,
        #[arg(long, default_value = "/var/lib/deskix")]
        data_dir: PathBuf,
    },
    /// Run the Deskix service daemon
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
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "dnode=info,deskix_lib=info".into()),
        )
        .init();

    let cli = Cli::parse();

    let res = match cli.command {
        Commands::Bind { server, data_dir } => bind::run_bind(&server, &data_dir).await,
        Commands::Service { data_dir } => service::run_service(&data_dir).await,
        Commands::Rollback => deploy::run_local_rollback().await,
    };

    if let Err(err) = res {
        error!("{err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_positional_bind_server() {
        let cli = Cli::try_parse_from(["dnode", "bind", "http://10.0.2.2:8080"]).unwrap();
        match cli.command {
            Commands::Bind { server, data_dir } => {
                assert_eq!(server, "http://10.0.2.2:8080");
                assert_eq!(data_dir, PathBuf::from("/var/lib/deskix"));
            }
            _ => panic!("expected bind command"),
        }

        let cli = Cli::try_parse_from([
            "dnode",
            "bind",
            "http://10.0.2.2:8080",
            "--data-dir",
            "/tmp/x",
        ])
        .unwrap();
        match cli.command {
            Commands::Bind { server, data_dir } => {
                assert_eq!(server, "http://10.0.2.2:8080");
                assert_eq!(data_dir, PathBuf::from("/tmp/x"));
            }
            _ => panic!("expected bind command"),
        }
    }
}
