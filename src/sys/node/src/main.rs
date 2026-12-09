use clap::{Parser, Subcommand};
use deskix_lib::PROTOCOL_VERSION;
use tracing::info;

#[derive(Parser)]
#[command(name = "dnode", about = "Deskix node CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Bind this NixOS machine to the server
    Bind {
        #[arg(long)]
        server: String,
    },
    /// Run the Deskix service daemon
    Service {
        #[arg(long, default_value = "/etc/deskix/node.json")]
        config: String,
    },
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();

    match cli.command {
        Commands::Bind { server } => {
            info!(protocol = PROTOCOL_VERSION, %server, "Bind stub ready (Slice 1)");
        }
        Commands::Service { config } => {
            info!(protocol = PROTOCOL_VERSION, %config, "Service daemon stub ready (Slice 1)");
        }
    }
}
