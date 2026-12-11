mod bind;
mod config;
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
        #[arg(long)]
        server: String,
        #[arg(long, default_value = "/var/lib/deskix")]
        data_dir: PathBuf,
    },
    /// Run the Deskix service daemon
    Service {
        #[arg(long, default_value = "/var/lib/deskix")]
        data_dir: PathBuf,
    },
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter("deskix_node=info")
        .init();

    let cli = Cli::parse();

    let res = match cli.command {
        Commands::Bind { server, data_dir } => bind::run_bind(&server, &data_dir).await,
        Commands::Service { data_dir } => service::run_service(&data_dir).await,
    };

    if let Err(err) = res {
        error!("{err}");
        std::process::exit(1);
    }
}
