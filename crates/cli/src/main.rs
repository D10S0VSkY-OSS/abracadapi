//! Turns an OpenAPI file into a Python SDK, an MCP server or a skill for agents.

mod mcp;
mod output;
mod sdk;
mod skill;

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
    /// Write a Python SDK
    Build(sdk::Args),
    /// Write a skill that teaches an agent to call the API
    Skill(skill::Args),
    /// Serve the API as MCP tools over standard input and output
    Mcp(mcp::Args),
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Build(args) => sdk::run(&args),
        Command::Skill(args) => skill::run(&args),
        Command::Mcp(args) => mcp::run(args),
    }
}

/// Reads the document and says on standard error what had to be left out.
fn read(path: &Path) -> Result<Api> {
    let api = Api::new(Document::read(path)?)?;
    api.warnings.iter().for_each(|warning| eprintln!("warning: {warning}"));
    Ok(api)
}
