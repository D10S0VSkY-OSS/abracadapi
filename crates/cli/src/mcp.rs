use std::{env, fs, net::SocketAddr, path::PathBuf, time::Duration};

use abracadapi_call::{Settings, Target};
use abracadapi_mcp::{Door, Options, ToolMode};
use anyhow::{Context, Result};
use clap::ValueEnum;

#[derive(clap::Args)]
pub struct Args {
    /// The OpenAPI document, in JSON or YAML: a file or an address
    document: PathBuf,
    /// How the variables with the credentials start: `ABRACADAPI_TOKEN`. They are not
    /// arguments because other programs can read the arguments of a process
    #[arg(long, default_value = "abracadapi")]
    name: String,
    /// The address of the API, when it is not the one in the document
    #[arg(long)]
    base_url: Option<String>,
    /// One tool per operation, or three tools to search among many
    #[arg(long, value_enum, default_value = "auto")]
    tools: Mode,
    /// Offer also the operations that create, change or delete
    #[arg(long)]
    allow_write: bool,
    /// Offer only the operations with this tag (repeat it for more)
    #[arg(long, value_name = "TAG")]
    only: Vec<String>,
    /// Let a path value contain slashes, as in `src/main.rs`
    #[arg(long)]
    allow_path_slashes: bool,
    /// Seconds to wait for each answer
    #[arg(long, default_value_t = 60)]
    timeout: u64,
    /// A header for every call, as in 'X-Tenant: a' (repeat it for more)
    #[arg(long, value_name = "HEADER")]
    header: Vec<String>,
    /// Certificates in PEM to trust besides those of the system
    #[arg(long, value_name = "FILE")]
    ca_cert: Option<PathBuf>,
    /// Serve over HTTP on this address, as in `127.0.0.1:8000`, and not over standard input and
    /// output. Clients show the token of the variable `ABRACADAPI_SERVER_TOKEN` (it starts as
    /// --name says), which is needed to listen to other machines
    #[arg(long, value_name = "ADDRESS")]
    http: Option<SocketAddr>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Mode {
    Auto,
    All,
    Search,
}

pub fn run(args: Args) -> Result<()> {
    let api = crate::source::read(&args.document)?;
    let base = args.base_url.or_else(|| api.base_url.clone());
    let base = base.context("the document does not say the host of the API: pass --base-url")?;
    let certificates = args.ca_cert.map(fs::read).transpose().context("cannot read --ca-cert")?;
    let target = Target::new(Settings {
        timeout: Duration::from_secs(args.timeout),
        base_url: base.clone(),
        certificates,
        headers: args.header,
        ..Settings::from_env(&api, &args.name)
    })?;
    if target.is_exposed() {
        eprintln!("warning: the credential travels without encryption to {base}");
    }
    let variable = abracadapi_plan::variable(&args.name, "server_token");
    let token = env::var(&variable).ok().filter(|token| !token.is_empty());
    let door = args.http.map(|address| Door { address, token });
    let options = Options {
        mode: match args.tools {
            Mode::Auto => ToolMode::Auto,
            Mode::All => ToolMode::All,
            Mode::Search => ToolMode::Search,
        },
        allow_write: args.allow_write,
        only: args.only,
        allow_path_slashes: args.allow_path_slashes,
    };
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(abracadapi_mcp::serve(api, target, &options, door))
}
