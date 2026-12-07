use clap::{Parser, Subcommand};
use deskix_core::PROTOCOL_VERSION;
use tracing::info;

#[derive(Parser)]
#[command(name = "deskix", about = "Deskix endpoint enrollment & node agent")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Enroll this NixOS machine with a Deskix control plane
    Enroll {
        #[arg(long)]
        server: String,
    },
    /// Run the persistent Deskix node daemon
    Agent {
        #[arg(long, default_value = "/etc/deskix/node.json")]
        config: String,
    },
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();

    match cli.command {
        Commands::Enroll { server } => {
            info!(protocol = PROTOCOL_VERSION, %server, "Enroll stub ready (Slice 1)");
        }
        Commands::Agent { config } => {
            info!(protocol = PROTOCOL_VERSION, %config, "Agent daemon stub ready (Slice 1)");
        }
    }
}
