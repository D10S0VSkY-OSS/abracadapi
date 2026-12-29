use std::{collections::BTreeMap, path::PathBuf};

use anyhow::{Result, bail};

use abracadapi_spec::Api;
use clap::ValueEnum;

use crate::{output, recipe::Recipe};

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
    /// The version of the package [default: the one of the document]
    #[arg(long)]
    package_version: Option<String>,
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
    let mut api = crate::read(&args.document)?;
    if api.operations.is_empty() {
        bail!("the document has no operations");
    }
    let (name, generate): (Name, Generate) = match args.lang {
        Language::Python => (abracadapi_python::package_name, abracadapi_python::generate),
        Language::Typescript => {
            (abracadapi_typescript::package_name, abracadapi_typescript::generate)
        }
        Language::Go => (abracadapi_go::package_name, abracadapi_go::generate),
        Language::Rust => (abracadapi_rust::package_name, abracadapi_rust::generate),
    };
    if let Some(version) = &args.package_version {
        if !is_version(version) {
            bail!("{version} is not a version such as 1.4.0");
        }
        api.version.clone_from(version);
    }
    let package = name(&api, args.package.as_deref());
    let files = generate(&api, &package);
    let language = args.lang.to_possible_value();
    let language = language.as_ref().map_or("", |value| value.get_name());
    // With the name, so that a new title does not change it.
    let recipe = Recipe::new("build", &args.document, &args.out)
        .with("--lang", Some(language))
        .with("--package", Some(&package))
        .with("--package-version", args.package_version.as_deref());
    output::write(&args.out, &files, &old, &recipe)?;
    let (operations, count) = (api.operations.len(), files.len());
    println!("{}: {operations} operations in {count} files", args.out.display());
    Ok(())
}

/// Three numbers, which the four languages take.
fn is_version(text: &str) -> bool {
    let is_number = |part: &str| part.parse::<u32>().is_ok_and(|n| n.to_string() == part);
    text.split('.').count() == 3 && text.split('.').all(is_number)
}
