//! Turns an OpenAPI file into SDKs, a command line program, an MCP server or a skill for agents.

mod app;
mod connect;
mod diff;
mod login;
mod mcp;
mod outcome;
mod output;
mod publish;
mod recipe;
mod sdk;
mod skill;
mod source;
mod update;

use abracadapi_app::Embedded;
use anyhow::Result;
use clap::{Parser, Subcommand};
use outcome::Outcome;
use std::process::ExitCode;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Give the result as JSON
    #[arg(long, global = true)]
    json: bool,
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
    /// Give the API to a coding agent, or teach it to use abracadapi
    Connect(connect::Args),
    /// Get the token of a person with a browser, for `mcp` and `connect`
    Login(login::Args),
    /// Forget the token of a login
    Logout(login::Out),
    /// Serve the API as MCP tools over standard input and output, or over HTTP
    Mcp(mcp::Args),
}

fn main() -> Result<ExitCode> {
    if let Some(mut embedded) = Embedded::of_this_program()? {
        return abracadapi_app::run(&mut embedded, std::env::args_os());
    }
    let cli = Cli::parse();
    run(cli.command)?.print(cli.json);
    Ok(ExitCode::SUCCESS)
}

fn run(command: Command) -> Result<Outcome> {
    match command {
        Command::Build(args) => sdk::run(&args),
        Command::Skill(args) => skill::run(&args),
        Command::Mcp(args) => mcp::run(args).map(|()| Outcome::default()),
        Command::Login(args) => login::run(&args),
        Command::Logout(args) => login::out(&args),
        Command::Cli(args) => app::run(args),
        Command::Connect(args) => connect::run(&args),
        Command::Diff(args) => diff::run(&args),
        Command::Update(args) => update::run(&args),
    }
}
