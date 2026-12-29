use std::path::PathBuf;

use abracadapi_diff::{compare, report};
use abracadapi_spec::{Api, Document};
use anyhow::Result;

#[derive(clap::Args)]
pub struct Args {
    /// The document before, or `-` to read it from standard input
    old: PathBuf,
    /// The document now
    new: PathBuf,
}

pub fn run(args: &Args) -> Result<()> {
    let old = Api::new(Document::read(&args.old)?)?;
    let new = crate::read(&args.new)?;
    print!("{}", report(&compare(&old, &new), &old.version, &new.version));
    Ok(())
}
