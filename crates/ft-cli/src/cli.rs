use clap::Parser;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "ft", version, about = "Universal File Transfer CLI")]
pub enum Cli {
    /// Send one or more files/folders
    Send {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        #[arg(long, default_value = "ws://127.0.0.1:4433")]
        relay: String,
        #[arg(long)]
        code: Option<String>,
    },
    /// Receive using a session code
    Receive {
        code: String,
        #[arg(short, long, default_value = ".")]
        output: PathBuf,
        #[arg(long, default_value = "ws://127.0.0.1:4433")]
        relay: String,
    },
    /// Resume an interrupted transfer
    Resume {
        code: String,
        #[arg(short, long, default_value = ".")]
        output: PathBuf,
        #[arg(long, default_value = "ws://127.0.0.1:4433")]
        relay: String,
    },
    /// Run your own relay server
    Serve {
        #[arg(long, default_value = "0.0.0.0:4433")]
        bind: String,
    },
    /// Run a local QUIC pinned-certificate smoke test
    #[command(hide = true)]
    QuicSmoke,
}
