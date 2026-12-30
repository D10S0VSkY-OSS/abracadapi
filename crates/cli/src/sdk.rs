use std::{collections::BTreeMap, path::PathBuf};

use anyhow::{Result, bail};

use abracadapi_spec::Api;
use clap::ValueEnum;

use crate::{outcome::Outcome, output, publish, recipe::Recipe, source};
use serde_json::json;

type Name = fn(&Api, Option<&str>) -> String;
type Generate = fn(&Api, &str) -> BTreeMap<PathBuf, String>;

#[derive(clap::Args)]
pub struct Args {
    /// The OpenAPI document, in JSON or YAML: a file or an address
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
    /// A file with the names of groups and methods, such as a `stainless.yml`
    #[arg(long, value_name = "FILE")]
    names: Option<PathBuf>,
    /// In TypeScript, check the answers of the API while the program runs, as Python and Rust do
    #[arg(long)]
    check_answers: bool,
    #[command(flatten)]
    publish: publish::Options,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Language {
    Python,
    Typescript,
    Go,
    Rust,
}

pub fn run(args: &Args) -> Result<Outcome> {
    if args.check_answers && !matches!(args.lang, Language::Typescript) {
        bail!("--check-answers is for TypeScript: Python and Rust already do it, and Go does not");
    }
    let (document, mut api) = source::local(&args.document)?;
    source::rename(&mut api, args.names.as_deref())?;
    let old = output::old_files(&args.out)?;
    let home = args.publish.home(&args.out)?;
    let license = args.publish.license.as_deref();
    if api.operations.is_empty() {
        bail!("the document has no operations");
    }
    let (name, generate): (Name, Generate) = match args.lang {
        Language::Python => (abracadapi_python::package_name, abracadapi_python::generate),
        Language::Typescript if args.check_answers => {
            (abracadapi_typescript::package_name, abracadapi_typescript::generate_checked)
        }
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
    let package = match (args.lang, &home) {
        (Language::Go, Some(home)) => {
            let module = home.module("");
            if args.package.as_ref().is_some_and(|asked| *asked != module) {
                bail!("a published Go module has the name of its place: leave out --package");
            }
            module
        }
        _ => name(&api, args.package.as_deref()),
    };
    if home.is_some() {
        api.version = three_numbers(&api.version);
    }
    if matches!((args.lang, &home, license), (Language::Rust, Some(_), None)) {
        bail!("crates.io asks for a licence: choose one, as in --license MIT");
    }
    let mut files = match (args.lang, &home) {
        (Language::Go, Some(home)) => generate(&api, &home.module(&api.version)),
        _ => generate(&api, &package),
    };
    publish::describe(&mut files, args.lang, home.as_ref(), license);
    let language = args.lang.to_possible_value();
    let language = language.as_ref().map_or("", |value| value.get_name());
    // With the name, so that a new title does not change it.
    let recipe = Recipe::new("build", &document, &args.out)
        .with("--lang", Some(language))
        .with("--package", Some(&package))
        .with("--package-version", args.package_version.as_deref())
        .with_file("--names", args.names.as_deref(), &args.out)
        .with_flag("--check-answers", args.check_answers)
        .with("--license", license)
        .with("--publish", home.as_ref().map(|_| "github"))
        .with("--repository", home.as_ref().map(|home| home.repository.as_str()));
    let workflow = home.as_ref().map(|home| home.write(args.lang, &package)).transpose()?;
    let version = home.is_some().then_some(api.version.as_str());
    output::write(&args.out, &files, &old, &recipe, version)?;
    let (operations, count) = (api.operations.len(), files.len());
    let mut text = format!("{}: {operations} operations in {count} files", args.out.display());
    if let Some(path) = &workflow {
        text.push_str(&format!(
            "
{}: it publishes; its first lines say what to do once",
            path.display()
        ));
    }
    let data = json!({
        "language": language,
        "package": package,
        "operations": operations,
        "files": count,
        "workflow": workflow.map(|path| path.to_string_lossy().into_owned()),
    });
    Ok(Outcome::written(&args.out, text, data))
}

/// `1.0` is `1.0.0`, and a version that is not made of numbers is the first one.
fn three_numbers(text: &str) -> String {
    let numbers = text.trim_start_matches('v').split('.').map(|part| part.parse::<u32>().ok());
    let mut numbers: Vec<u32> = numbers.collect::<Option<_>>().unwrap_or_default();
    if numbers.is_empty() || numbers.len() > 3 {
        return "0.1.0".to_owned();
    }
    numbers.resize(3, 0);
    numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(".")
}

/// Three numbers, which the four languages take.
fn is_version(text: &str) -> bool {
    let is_number = |part: &str| part.parse::<u32>().is_ok_and(|n| n.to_string() == part);
    text.split('.').count() == 3 && text.split('.').all(is_number)
}
