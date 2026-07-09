mod cli;
mod crypto;
mod pairing;
mod progress;
mod quic;
mod transfer;

use clap::Parser;
use cli::Cli;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .without_time()
        .init();

    match Cli::parse() {
        Cli::Send { paths, relay, code } => {
            transfer::sender::send(paths, relay, code).await?;
        }
        Cli::Receive {
            code,
            output,
            relay,
        } => {
            transfer::receiver::receive(code, output, relay).await?;
        }
        Cli::Resume {
            code,
            output,
            relay,
        } => {
            transfer::receiver::receive(code, output, relay).await?;
        }
        Cli::Serve { bind } => {
            ft_relay::run(&bind).await?;
        }
        Cli::QuicSmoke => {
            quic::smoke_test().await?;
            println!("QUIC pinned-certificate smoke test passed.");
        }
    }
    Ok(())
}
