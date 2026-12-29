//! Turns an OpenAPI file into SDKs, a command line program, an MCP server or a skill for agents.

mod app;
mod mcp;
mod output;
mod sdk;
mod skill;

use anyhow::Result;
use api2sdk_app::Embedded;
use api2sdk_spec::{Api, Document};
use clap::{Parser, Subcommand};
use std::{path::Path, process::ExitCode};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write an SDK in Python, TypeScript, Go or Rust
    Build(sdk::Args),
    /// Write a skill that teaches an agent to call the API
    Skill(skill::Args),
    /// Write a program that calls the API from the command line
    Cli(app::Args),
    /// Serve the API as MCP tools over standard input and output
    Mcp(mcp::Args),
}

fn main() -> Result<ExitCode> {
    if let Some(mut embedded) = Embedded::of_this_program()? {
        return api2sdk_app::run(&mut embedded, std::env::args_os());
    }
    match Cli::parse().command {
        Command::Build(args) => sdk::run(&args),
        Command::Skill(args) => skill::run(&args),
        Command::Mcp(args) => mcp::run(args),
        Command::Cli(args) => app::run(args),
    }?;
    Ok(ExitCode::SUCCESS)
}

/// Reads the document and says on standard error what had to be left out.
fn read(path: &Path) -> Result<Api> {
    let api = Api::new(Document::read(path)?)?;
    api.warnings.iter().for_each(|warning| eprintln!("warning: {warning}"));
    Ok(api)
}
