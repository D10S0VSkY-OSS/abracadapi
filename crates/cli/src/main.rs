//! Turns an OpenAPI file into SDKs, a command line program, an MCP server or a skill for agents.

mod app;
mod diff;
mod mcp;
mod output;
mod publish;
mod recipe;
mod sdk;
mod skill;
mod update;

use abracadapi_app::Embedded;
use abracadapi_spec::{Api, Document};
use anyhow::Result;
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
    /// Say what changed between two versions of a document, and what it breaks
    Diff(diff::Args),
    /// Write again all that this tool wrote in a folder, with the same options
    Update(update::Args),
    /// Serve the API as MCP tools over standard input and output
    Mcp(mcp::Args),
}

fn main() -> Result<ExitCode> {
    if let Some(mut embedded) = Embedded::of_this_program()? {
        return abracadapi_app::run(&mut embedded, std::env::args_os());
    }
    run(Cli::parse().command)?;
    Ok(ExitCode::SUCCESS)
}

fn run(command: Command) -> Result<()> {
    match command {
        Command::Build(args) => sdk::run(&args),
        Command::Skill(args) => skill::run(&args),
        Command::Mcp(args) => mcp::run(args),
        Command::Cli(args) => app::run(args),
        Command::Diff(args) => diff::run(&args),
        Command::Update(args) => update::run(&args),
    }
}

/// Reads the document and says on standard error what had to be left out.
fn read(path: &Path) -> Result<Api> {
    let api = Api::new(Document::read(path)?)?;
    api.warnings.iter().for_each(|warning| eprintln!("warning: {warning}"));
    Ok(api)
}
