use artcraft_server::{ipc, mcp};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "craft-server",
    version,
    about = "Motor local de ArtCraft para Windows x64"
)]
struct Options {
    #[arg(long, global = true, value_name = "DIRECTORIO")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Conectar un cliente MCP por entrada y salida estándar.
    Mcp,
}

fn main() -> anyhow::Result<()> {
    let options = Options::parse();
    let root = options.data_dir.map(Ok).unwrap_or_else(ipc::default_root)?;
    match options.command {
        Some(Command::Mcp) => mcp::serve(&root),
        None => ipc::serve(&root),
    }
}
