//! Turns an OpenAPI file into a Python SDK or an MCP server.

mod mcp;

use anyhow::Result;
use api2sdk_spec::{Api, Document};
use clap::{Parser, Subcommand};
use std::path::Path;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the API as MCP tools over standard input and output
    Mcp(mcp::Args),
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Mcp(args) => mcp::run(args),
    }
}

/// Reads the document and says on standard error what had to be left out.
fn read(path: &Path) -> Result<Api> {
    let api = Api::new(Document::read(path)?)?;
    api.warnings.iter().for_each(|warning| eprintln!("warning: {warning}"));
    Ok(api)
}
