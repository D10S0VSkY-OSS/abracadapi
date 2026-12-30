use std::path::PathBuf;

use abracadapi_diff::{Change, Level, compare, next_version, report};
use abracadapi_spec::Api;
use anyhow::Result;
use serde_json::{Value, json};

use crate::{outcome::Outcome, source};

#[derive(clap::Args)]
pub struct Args {
    /// The document before, an address, or `-` for standard input
    old: PathBuf,
    /// The document now
    new: PathBuf,
    /// The names that the SDKs were written with
    #[arg(long, value_name = "FILE")]
    names: Option<PathBuf>,
}

pub fn run(args: &Args) -> Result<Outcome> {
    let mut old = Api::new(source::load(&args.old)?.1)?;
    let mut new = source::read(&args.new)?;
    let names = args.names.as_deref();
    source::rename(&mut new, names)?;
    source::rename_quietly(&mut old, names)?;
    Ok(outcome(&compare(&old, &new), &old, &new))
}

pub fn outcome(changes: &[Change], old: &Api, new: &Api) -> Outcome {
    let text = report(changes, &old.version, &new.version).trim_end().to_owned();
    let one = |change: &Change| {
        let level = match change.level {
            Level::Breaking => "breaking",
            Level::New => "new",
            Level::Other => "other",
        };
        json!({ "level": level, "text": change.text })
    };
    let data = json!({
        "breaking": changes.iter().any(|change| change.level == Level::Breaking),
        "next_version": next_version(changes, &old.version, None),
        "changes": changes.iter().map(one).collect::<Vec<Value>>(),
    });
    Outcome { text, data }
}
