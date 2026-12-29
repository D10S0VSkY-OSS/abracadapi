use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use abracadapi_app::{Embedded, is_ours};
use abracadapi_diff::{compare, next_version, report};
use abracadapi_spec::{Api, Document};
use anyhow::{Context, Result, bail};
use clap::Parser;

use crate::{Cli, Command, output, recipe::clean};

/// Folders that never have anything to write again.
const SKIPPED: [&str; 2] = ["node_modules", "target"];

#[derive(clap::Args)]
pub struct Args {
    /// Where to look for SDKs, skills and programs, also inside its folders
    #[arg(default_value = ".")]
    folder: PathBuf,
    /// The new version of the document, or `-` for standard input: it replaces the old one,
    /// and what changed is shown
    #[arg(long, value_name = "DOCUMENT")]
    from: Option<PathBuf>,
}

/// The option of `build` that this command raises.
const VERSION: &str = "--package-version=";
/// The version of an SDK when its document has none that serves.
const FIRST: &str = "0.1.0";

/// Something that was written before.
struct Written {
    path: PathBuf,
    document: PathBuf,
    /// The command, without the document and `--out`.
    command: String,
    options: Vec<String>,
}

pub fn run(args: &Args) -> Result<()> {
    let mut found = Vec::new();
    find(&args.folder, &mut found)?;
    if found.is_empty() {
        bail!("there is nothing of abracadapi in {}", args.folder.display());
    }
    if let Some(from) = &args.from {
        replace(&mut found, from)?;
    }
    found.into_iter().try_for_each(|one| {
        let path = one.path.clone();
        again(one).with_context(|| format!("cannot update {}", path.display()))
    })
}

fn find(path: &Path, found: &mut Vec<Written>) -> Result<()> {
    if path.is_dir() {
        if let Some(words) = output::recipe(path)? {
            found.extend(written(path, words));
            return Ok(());
        }
        let mut inside: Vec<_> = fs::read_dir(path)?.collect::<std::io::Result<_>>()?;
        inside.sort_by_key(fs::DirEntry::file_name);
        for entry in inside {
            let name = entry.file_name().to_string_lossy().into_owned();
            // A link may lead out of the folder, or back to it.
            let is_link = entry.file_type()?.is_symlink();
            if !is_link && !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) {
                find(&entry.path(), found)?;
            }
        }
    } else if is_ours(path)
        && let Some(program) = Embedded::of(path)?
    {
        found.extend(written(path, program.recipe));
    }
    Ok(())
}

fn written(path: &Path, words: Vec<String>) -> Option<Written> {
    let mut words = words.into_iter();
    let (Some(command), Some(document)) = (words.next(), words.next()) else {
        eprintln!("warning: {} does not know its document: write it again", path.display());
        return None;
    };
    let document = clean(&path.join(document))?;
    Some(Written { path: path.to_owned(), document, command, options: words.collect() })
}

/// Puts the new document in the place of the old one, says what changed and raises the
/// version of the SDKs.
fn replace(found: &mut [Written], from: &Path) -> Result<()> {
    let mut documents: Vec<&Path> = found.iter().map(|one| one.document.as_path()).collect();
    documents.sort_unstable();
    documents.dedup();
    let [document] = documents[..] else {
        bail!("there are several documents: choose the folder of one of them");
    };
    let text = match from.as_os_str() == "-" {
        true => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text)?;
            text
        }
        false => {
            fs::read_to_string(from).with_context(|| format!("cannot read {}", from.display()))?
        }
    };
    let new = Document::parse(&text).with_context(|| format!("cannot use {}", from.display()))?;
    let new = Api::new(new)?;
    if new.operations.is_empty() {
        bail!("the new document has no operations");
    }
    let old = Api::new(Document::read(document)?)?;
    let changes = compare(&old, &new);
    println!("{}", report(&changes, &old.version, &new.version));
    let said = (old.version != new.version).then_some(new.version.as_str());
    fs::write(document, text).with_context(|| format!("cannot write {}", document.display()))?;
    for one in found.iter_mut().filter(|one| one.command == "build") {
        let kept = one.options.iter().position(|word| word.starts_with(VERSION));
        let kept = kept.map(|at| one.options.remove(at));
        let current = kept.as_deref().and_then(|word| word.strip_prefix(VERSION));
        let current = current.unwrap_or(&old.version);
        let next =
            next_version(&changes, current, said).or_else(|| next_version(&changes, FIRST, said));
        let version = next.map(|next| format!("{VERSION}{next}")).or(kept);
        one.options.extend(version);
    }
    Ok(())
}

fn again(one: Written) -> Result<()> {
    let start = ["abracadapi".to_owned(), one.command];
    let paths = [one.document.into_os_string(), "--out".into(), one.path.into_os_string()];
    let words = start.into_iter().chain(one.options).map(Into::into).chain(paths);
    match Cli::try_parse_from(words)?.command {
        command @ (Command::Build(_) | Command::Skill(_) | Command::Cli(_)) => crate::run(command),
        _ => bail!("its command is not one that writes"),
    }
}
