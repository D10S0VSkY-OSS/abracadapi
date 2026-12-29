//! What a package needs to reach its registry by itself: who it belongs to, and a workflow of
//! GitHub that tests it and publishes each new version.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail};
use clap::ValueEnum;

use crate::{recipe::clean, sdk::Language};

/// The first line of the files that are ours.
const MARK: &str = "Written by abracadapi, which writes it again: changes made here are lost.";

#[derive(clap::Args)]
pub struct Options {
    /// Also write the workflow that tests the package and publishes each new version
    #[arg(long, value_enum)]
    publish: Option<Place>,
    /// Where the code lives, as `owner/name` [default: the remote `origin` of the folder]
    #[arg(long, requires = "publish")]
    repository: Option<String>,
    /// The licence of the package, such as MIT. Without it, the package has none
    #[arg(long)]
    pub license: Option<String>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Place {
    Github,
}

/// Where a package is published from.
pub struct Home {
    /// `owner/name`
    pub repository: String,
    /// The folder of the package inside the repository.
    folder: String,
    root: PathBuf,
}

impl Options {
    /// The place of the package, when it has to be published.
    pub fn home(&self, out: &Path) -> Result<Option<Home>> {
        let is_name =
            |text: &str| text.chars().all(|c| c.is_ascii_alphanumeric() || " .+-()".contains(c));
        if let Some(license) =
            self.license.as_deref().filter(|text| text.is_empty() || !is_name(text))
        {
            bail!("{license:?} is not a licence such as MIT or Apache-2.0");
        }
        let Some(Place::Github) = self.publish else { return Ok(None) };
        let out = clean(out).context("the folder has no path")?;
        let Some(root) = out.ancestors().skip(1).find(|folder| folder.join(".git").exists()) else {
            bail!("--publish needs a folder inside a git repository: run `git init` first");
        };
        let parts = out.strip_prefix(root)?.components();
        let parts: Vec<_> = parts.map(|part| part.as_os_str().to_string_lossy()).collect();
        let folder = parts.join("/");
        // It goes inside the workflow, where other characters would mean something else.
        if !folder.chars().all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c)) {
            bail!(
                "to publish it, the folder {folder:?} can only have letters, numbers, `.`, `_` and `-`"
            );
        }
        let repository = match &self.repository {
            Some(given) => repository(given),
            None => origin(root).as_deref().and_then(repository),
        };
        let repository = repository
            .context("say in which repository of GitHub it will be: --repository owner/name")?;
        Ok(Some(Home { repository, folder, root: root.to_owned() }))
    }
}

fn origin(root: &Path) -> Option<String> {
    let git =
        Command::new("git").arg("-C").arg(root).args(["remote", "get-url", "origin"]).output();
    String::from_utf8(git.ok()?.stdout).ok()
}

/// `owner/name`, from itself or from an address of GitHub.
fn repository(text: &str) -> Option<String> {
    let text = text.trim();
    let end = text.rsplit_once("github.com").map_or(text, |(_, end)| end);
    let end = end.trim_start_matches([':', '/']).trim_end_matches('/');
    let end = end.strip_suffix(".git").unwrap_or(end);
    let is_name = |part: &str| {
        let is_plain = part.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
        is_plain && !part.trim_matches('.').is_empty()
    };
    let (owner, name) = end.split_once('/')?;
    (is_name(owner) && is_name(name)).then(|| end.to_owned())
}

impl Home {
    /// The path of a Go module, which has to be where its code is. From the second major
    /// version, the number is part of it.
    pub fn module(&self, version: &str) -> String {
        let path = format!("github.com/{}/{}", self.repository, self.folder);
        match version.split('.').next() {
            None | Some("" | "0" | "1") => path,
            Some(major) => format!("{path}/v{major}"),
        }
    }

    /// Writes the workflow and says where.
    pub fn write(&self, language: Language, package: &str) -> Result<PathBuf> {
        let (steps, published) = match language {
            Language::Python => (
                include_str!("publish/python.yml"),
                "https://pypi.org/pypi/{package}/$version/json",
            ),
            Language::Typescript => (
                include_str!("publish/typescript.yml"),
                "https://registry.npmjs.org/{package}/$version",
            ),
            Language::Rust => (
                include_str!("publish/rust.yml"),
                "https://crates.io/api/v1/crates/{package}/$version",
            ),
            Language::Go => (
                include_str!("publish/go.yml"),
                "https://api.github.com/repos/{repository}/git/ref/tags/{folder}/v$version\" \\\n            \
                 --header \"authorization: Bearer ${{ github.token }}",
            ),
        };
        let mut steps = steps.split("===\n");
        let mut next = || steps.next().unwrap_or_default();
        let label = self.folder.replace('/', "-");
        let file = format!("publish-{label}.yml");
        let module = package;
        let hyphens = package.replace('_', "-");
        let package = if matches!(language, Language::Python) { &hyphens } else { package };
        let mut text = include_str!("publish/workflow.yml").to_owned();
        for (name, value) in [
            ("{first}\n", next()),
            ("{build}", next()),
            ("{publish}\n", next()),
            ("{published}", published),
            ("{mark}", MARK),
            ("{label}", &label),
            ("{file}", &file),
            ("{folder}", &self.folder),
            ("{repository}", &self.repository),
            ("{package}", package),
            ("{module}", module),
        ] {
            text = text.replace(name, value);
        }
        let folder = self.root.join(".github/workflows");
        let path = folder.join(&file);
        if path.exists() && !fs::read_to_string(&path)?.contains(MARK) {
            bail!("{} exists and abracadapi did not write it: move it", path.display());
        }
        fs::create_dir_all(&folder)?;
        fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))?;
        Ok(path)
    }
}

/// Adds the repository and the licence to the file that describes the package.
pub fn describe(
    files: &mut BTreeMap<PathBuf, String>,
    language: Language,
    home: Option<&Home>,
    license: Option<&str>,
) {
    let url = home.map(|home| format!("https://github.com/{}", home.repository));
    let (name, after) = match language {
        Language::Python => ("pyproject.toml", "\nreadme = \"README.md\"\n"),
        Language::Rust => ("Cargo.toml", "\nreadme = \"README.md\"\n"),
        Language::Typescript => ("package.json", "\n\t\"type\": \"module\",\n"),
        // A module has neither of them.
        Language::Go => return,
    };
    let mut lines = after.to_owned();
    if let Some(license) = license {
        lines.push_str(&match language {
            Language::Typescript => format!("\t\"license\": \"{license}\",\n"),
            _ => format!("license = \"{license}\"\n"),
        });
    }
    if let (Some(url), Some(home)) = (url, home) {
        lines.push_str(&match language {
            Language::Python => format!("urls = {{ Repository = \"{url}\" }}\n"),
            Language::Typescript => format!(
                "\t\"repository\": {{\n\t\t\"type\": \"git\",\n\t\t\"url\": \"git+{url}.git\",\n\
                 \t\t\"directory\": \"{}\"\n\t}},\n",
                home.folder
            ),
            _ => format!("repository = \"{url}\"\n"),
        });
    }
    if let Some(text) = files.get_mut(Path::new(name)) {
        *text = text.replacen(after, &lines, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::repository;

    #[test]
    fn a_repository_is_read_from_its_address() {
        for text in [
            "acme/shop",
            "git@github.com:acme/shop.git\n",
            "https://github.com/acme/shop",
            "https://user@github.com/acme/shop.git",
            "ssh://git@github.com/acme/shop.git",
        ] {
            assert_eq!(repository(text).as_deref(), Some("acme/shop"), "{text}");
        }
        for text in
            ["", "acme", "https://gitlab.com/acme/shop", "acme/${{ x }}", "acme/..", "a/b/c"]
        {
            assert_eq!(repository(text), None, "{text}");
        }
    }
}
