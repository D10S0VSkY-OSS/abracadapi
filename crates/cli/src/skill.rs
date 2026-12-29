use std::path::{PathBuf, absolute};

use abracadapi_skill::Skill;
use anyhow::{Context, Result};

use crate::{output, recipe::Recipe};

#[derive(clap::Args)]
pub struct Args {
    /// The OpenAPI document, in JSON or YAML
    document: PathBuf,
    /// The folder of the skill, which also gives its name: `skills/my-api`
    #[arg(long)]
    out: PathBuf,
    /// The address of the API, when it is not the one in the document
    #[arg(long)]
    base_url: Option<String>,
    /// Teach also the operations that create, change or delete
    #[arg(long)]
    allow_write: bool,
    /// Teach only the operations with this tag (repeat it for more)
    #[arg(long, value_name = "TAG")]
    only: Vec<String>,
}

pub fn run(args: &Args) -> Result<()> {
    let old = output::old_files(&args.out)?;
    let out = absolute(&args.out)?;
    let name = out.file_name().context("--out has to end in the name of the skill")?;
    let name = name.to_string_lossy();
    let mut api = crate::read(&args.document)?;
    let hidden_writes = api.narrow(&args.only, args.allow_write)?;
    let base = args.base_url.clone().or_else(|| api.base_url.clone());
    let base = base.context("the document has no server address: pass --base-url")?;
    let skill = Skill { name: &name, base_url: base.trim_end_matches('/'), hidden_writes };
    let files = abracadapi_skill::generate(&api, &skill)?;
    let recipe = Recipe::new("skill", &args.document, &args.out)
        .with("--base-url", args.base_url.as_deref())
        .with_choice(&args.only, args.allow_write);
    output::write(&args.out, &files, &old, &recipe, None)?;
    println!("{}: {} operations", args.out.display(), api.operations.len());
    if hidden_writes > 0 {
        println!("{hidden_writes} operations that write were left out (--allow-write adds them)");
    }
    Ok(())
}
