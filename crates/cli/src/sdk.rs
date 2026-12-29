use std::{collections::BTreeMap, path::PathBuf};

use anyhow::{Result, bail};

use api2sdk_spec::Api;
use clap::ValueEnum;

use crate::output;

type Name = fn(&Api, Option<&str>) -> String;
type Generate = fn(&Api, &str) -> BTreeMap<PathBuf, String>;

#[derive(clap::Args)]
pub struct Args {
    /// The OpenAPI document, in JSON or YAML
    document: PathBuf,
    /// The folder of the SDK: a new one, or one that this tool wrote before
    #[arg(long)]
    out: PathBuf,
    #[arg(long, value_enum, default_value = "python")]
    lang: Language,
    /// The name of the package [default: from the title of the API]
    #[arg(long)]
    package: Option<String>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Language {
    Python,
    Typescript,
    Go,
    Rust,
}

pub fn run(args: &Args) -> Result<()> {
    let old = output::old_files(&args.out)?;
    let api = crate::read(&args.document)?;
    if api.operations.is_empty() {
        bail!("the document has no operations");
    }
    let (name, generate): (Name, Generate) = match args.lang {
        Language::Python => (api2sdk_python::package_name, api2sdk_python::generate),
        Language::Typescript => (api2sdk_typescript::package_name, api2sdk_typescript::generate),
        Language::Go => (api2sdk_go::package_name, api2sdk_go::generate),
        Language::Rust => (api2sdk_rust::package_name, api2sdk_rust::generate),
    };
    let files = generate(&api, &name(&api, args.package.as_deref()));
    output::write(&args.out, &files, &old)?;
    let (operations, count) = (api.operations.len(), files.len());
    println!("{}: {operations} operations in {count} files", args.out.display());
    Ok(())
}
