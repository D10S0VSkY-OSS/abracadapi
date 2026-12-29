use std::path::PathBuf;

use abracadapi_app::Embedded;
use abracadapi_plan::variable;
use anyhow::{Context, Result, bail};

use crate::{outcome::Outcome, recipe::Recipe, source};
use serde_json::json;

#[derive(clap::Args)]
pub struct Args {
    /// The OpenAPI document, in JSON or YAML: a file or an address
    document: PathBuf,
    /// The program to write, which also gives its name: `bin/shop`
    #[arg(long)]
    out: PathBuf,
    /// The address of the API, when it is not the one in the document
    #[arg(long)]
    base_url: Option<String>,
    /// Include also the operations that create, change or delete
    #[arg(long)]
    allow_write: bool,
    /// Include only the operations with this tag (repeat it for more)
    #[arg(long, value_name = "TAG")]
    only: Vec<String>,
}

pub fn run(args: Args) -> Result<Outcome> {
    let document = source::local(&args.document)?;
    let mut api = source::read(&document)?;
    let mut out = args.out;
    let name = out.file_stem().context("--out has to end in the name of the program")?;
    let name = name.to_string_lossy().into_owned();
    if cfg!(windows) {
        out.set_extension("exe");
    }
    if out.exists() && !abracadapi_app::is_ours(&out) {
        bail!("{} is not a program of abracadapi: choose another name", out.display());
    }
    let recipe = Recipe::new("cli", &document, &out)
        .with("--base-url", args.base_url.as_deref())
        .with_choice(&args.only, args.allow_write);
    let embedded = Embedded {
        name,
        recipe: recipe.words(),
        base_url: args.base_url,
        allow_write: args.allow_write,
        only: args.only,
        document: api.document.root().clone(),
    };
    // First, so that a wrong tag does not leave a program behind.
    let hidden = api.narrow(&embedded.only, embedded.allow_write)?;
    abracadapi_app::write(&out, &embedded)?;
    let (count, variable) = (api.operations.len(), variable(&embedded.name, "token"));
    let mut text =
        format!("{}: {count} operations\nThe credential goes in {variable}", out.display());
    if hidden > 0 {
        text.push_str(&format!(
            "\n{hidden} operations that write were left out (--allow-write adds them)"
        ));
    }
    let data = json!({ "operations": count, "left_out": hidden, "variable": variable });
    Ok(Outcome::written(&out, text, data))
}
