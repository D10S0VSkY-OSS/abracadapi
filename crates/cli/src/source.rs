//! Where a document comes from: a file, standard input or an address.

use std::{
    fs,
    path::{Path, PathBuf},
};

use abracadapi_spec::{Api, Document};
use anyhow::{Context, Result, bail};
use serde_json::Value;

fn address(path: &Path) -> Option<&str> {
    path.to_str().filter(|text| text.starts_with("https://") || text.starts_with("http://"))
}

/// The text of a document, and what it says.
pub fn load(path: &Path) -> Result<(String, Document)> {
    let parse = |text: &str| {
        Document::parse(text).with_context(|| format!("cannot use {}", path.display()))
    };
    if let Some(url) = address(path) {
        let downloaded = abracadapi_call::download(url);
        let (text, host) = downloaded.with_context(|| format!("cannot read {url}"))?;
        let document = parse(&text)?;
        return with_host(text, document, &host);
    }
    let text = if path.as_os_str() == "-" {
        std::io::read_to_string(std::io::stdin())?
    } else {
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?
    };
    let document = parse(&text)?;
    Ok((text, document))
}

/// OpenAPI lets a server be only a path, such as `/api/v3`: its host is the one of the document.
/// shortcut: a YAML document that changes is saved as JSON, which YAML reads too, without its
/// comments; edit the text when somebody misses them.
fn with_host(text: String, document: Document, host: &str) -> Result<(String, Document)> {
    // `//a.test` already has a host.
    let is_path = |url: &str| url.starts_with('/') && !url.starts_with("//");
    let servers = document.root().get("servers").and_then(Value::as_array).into_iter().flatten();
    let mut urls = servers.filter_map(|server| server.get("url")?.as_str());
    if !urls.any(is_path) {
        return Ok((text, document));
    }
    let mut root = document.root().clone();
    let servers = root.get_mut("servers").and_then(Value::as_array_mut).into_iter().flatten();
    for url in servers.filter_map(|server| server.get_mut("url")) {
        if let Some(path) = url.as_str().filter(|url| is_path(url)) {
            *url = format!("{host}{path}").into();
        }
    }
    Ok((format!("{root:#}\n"), Document::from_value(root)?))
}

/// Reads the document and says on standard error what had to be left out.
pub fn read(path: &Path) -> Result<Api> {
    warned(load(path)?.1)
}

/// Gives the methods the names of a file, and says which ones it could not use.
pub fn rename(api: &mut Api, names: Option<&Path>) -> Result<()> {
    let warnings = rename_quietly(api, names)?;
    warnings.iter().for_each(|warning| eprintln!("warning: {warning}"));
    Ok(())
}

/// The same for the second time that a file is used.
pub fn rename_quietly(api: &mut Api, names: Option<&Path>) -> Result<Vec<String>> {
    let Some(path) = names else { return Ok(Vec::new()) };
    let text = fs::read_to_string(path);
    let text = text.with_context(|| format!("cannot read {}", path.display()))?;
    api.rename(&text).with_context(|| format!("cannot use {}", path.display()))
}

fn warned(document: Document) -> Result<Api> {
    let api = Api::new(document)?;
    api.warnings.iter().for_each(|warning| eprintln!("warning: {warning}"));
    Ok(api)
}

/// The document and its file: the one of an address is saved in this folder, because `update`
/// has to know what the API was like.
pub fn local(path: &Path) -> Result<(PathBuf, Api)> {
    let (text, document) = load(path)?;
    let api = warned(document)?;
    let Some(url) = address(path) else { return Ok((path.to_owned(), api)) };
    let file = PathBuf::from(file_name(url, &text));
    if file.exists() && fs::read_to_string(&file)? != text {
        bail!("{} is here and is different: use `update --from {url}`", file.display());
    }
    fs::write(&file, text).with_context(|| format!("cannot write {}", file.display()))?;
    eprintln!("The document is now in {}", file.display());
    Ok((file, api))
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
