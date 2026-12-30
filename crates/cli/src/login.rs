use std::path::PathBuf;

use anyhow::{Context, Result};
use serde_json::json;

use crate::{outcome::Outcome, source};

#[derive(clap::Args)]
pub struct Args {
    /// The OpenAPI document, in JSON or YAML: a file or an address
    document: PathBuf,
    /// The same as in `mcp` and `connect`: it starts the variables, as in `SHOP_CLIENT_ID`
    #[arg(long, default_value = "abracadapi")]
    name: String,
    /// The address of the API, when it is not the one in the document
    #[arg(long)]
    base_url: Option<String>,
    #[command(flatten)]
    options: abracadapi_app::LoginOptions,
}

#[derive(clap::Args)]
pub struct Out {
    /// The name that the login has
    #[arg(long, default_value = "abracadapi")]
    name: String,
}

pub fn run(args: &Args) -> Result<Outcome> {
    let api = source::read(&args.document)?;
    let base = args.base_url.as_ref().or(api.base_url.as_ref());
    let base = base.context("the document does not say the host of the API: pass --base-url")?;
    let text = abracadapi_app::login(&api, &args.name, base, &args.options)?;
    Ok(Outcome { text, data: json!({ "name": args.name }) })
}

pub fn out(args: &Out) -> Result<Outcome> {
    let text = abracadapi_app::logout(&args.name)?;
    Ok(Outcome { text, data: json!({ "name": args.name }) })
}
