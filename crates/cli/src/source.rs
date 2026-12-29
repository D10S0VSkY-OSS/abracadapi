//! Where a document comes from: a file, standard input or an address.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use abracadapi_spec::{Api, Document};
use anyhow::{Context, Result, bail};

fn address(path: &Path) -> Option<&str> {
    path.to_str().filter(|text| text.starts_with("https://") || text.starts_with("http://"))
}

pub fn text(path: &Path) -> Result<String> {
    if let Some(url) = address(path) {
        return abracadapi_call::download(url).with_context(|| format!("cannot read {url}"));
    }
    if path.as_os_str() == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text)?;
        return Ok(text);
    }
    fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
}

pub fn parse(text: &str, path: &Path) -> Result<Api> {
    let document = Document::parse(text);
    Api::new(document.with_context(|| format!("cannot use {}", path.display()))?)
}

/// Reads the document and says on standard error what had to be left out.
pub fn read(path: &Path) -> Result<Api> {
    let api = parse(&text(path)?, path)?;
    api.warnings.iter().for_each(|warning| eprintln!("warning: {warning}"));
    Ok(api)
}

/// The document as a file: the one of an address is saved in this folder, because `update` has
/// to know what the API was like.
pub fn local(path: &Path) -> Result<PathBuf> {
    let Some(url) = address(path) else { return Ok(path.to_owned()) };
    let text = text(path)?;
    parse(&text, path)?;
    let file = PathBuf::from(file_name(url, &text));
    if file.exists() && fs::read_to_string(&file)? != text {
        bail!("{} is here and is different: use `update --from {url}`", file.display());
    }
    fs::write(&file, text).with_context(|| format!("cannot write {}", file.display()))?;
    eprintln!("The document is now in {}", file.display());
    Ok(file)
}

/// The end of the address when it is a plain name of a file, or `openapi.json`.
fn file_name(url: &str, text: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let name = path.rsplit('/').next().unwrap_or_default();
    let is_plain = name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    let is_document = [".json", ".yaml", ".yml"].iter().any(|end| name.ends_with(end));
    if is_plain && is_document && !name.starts_with(['.', '-']) {
        return name.to_owned();
    }
    let is_json = text.trim_start().starts_with('{');
    if is_json { "openapi.json" } else { "openapi.yaml" }.to_owned()
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn an_address_cannot_choose_another_place() {
        for (url, name) in [
            ("https://a.test/v1/shop.yaml?x=1", "shop.yaml"),
            ("https://a.test/openapi", "openapi.json"),
            ("https://a.test/..", "openapi.json"),
            ("https://a.test/.json", "openapi.json"),
            ("https://a.test/..%2F..%2Fx.json", "openapi.json"),
            ("https://a.test/a\\b.json", "openapi.json"),
        ] {
            assert_eq!(file_name(url, "{}"), name, "{url}");
        }
    }
}
