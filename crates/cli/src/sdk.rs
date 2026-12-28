use std::path::PathBuf;

use anyhow::{Result, bail};

use crate::output;

#[derive(clap::Args)]
pub struct Args {
    /// The OpenAPI document, in JSON or YAML
    document: PathBuf,
    /// The folder of the SDK: a new one, or one that this tool wrote before
    #[arg(long)]
    out: PathBuf,
    /// The name of the Python package [default: from the title of the API]
    #[arg(long)]
    package: Option<String>,
}

pub fn run(args: &Args) -> Result<()> {
    let old = output::old_files(&args.out)?;
    let api = crate::read(&args.document)?;
    if api.operations.is_empty() {
        bail!("the document has no operations");
    }
    let package = api2sdk_sdk::package_name(&api, args.package.as_deref());
    let files = api2sdk_sdk::generate(&api, &package);
    output::write(&args.out, &files, &old)?;
    let (operations, count) = (api.operations.len(), files.len());
    println!("{}: {operations} operations in {count} files", args.out.display());
    Ok(())
}
