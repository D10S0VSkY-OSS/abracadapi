//! Writes a Go SDK from an OpenAPI document.

mod client;
mod method;
mod names;
mod project;
mod runtime;
mod service;
mod text;
mod types;

use std::{collections::BTreeMap, path::PathBuf};

use abracadapi_plan::{groups, title};
use abracadapi_spec::{Api, Auth, without_accents};

use names::{Scope, exported};
use types::{Declaration, Side, Types};

/// A file of types longer than this is split by their first letter.
const LONG: usize = 100_000;

/// The path of the module: the one asked for, or the title of the API.
pub fn package_name(api: &Api, asked: Option<&str>) -> String {
    names::module(title(&api.title, asked))
}

/// Every file of the SDK, by its path inside the output folder.
pub fn generate(api: &Api, module: &str) -> BTreeMap<PathBuf, String> {
    let word = names::last_word(module);
    let package = names::package(&word);
    let mut types = Types::new(&api.document);
    let mut fields = Scope::default();
    let names = Scope::new(&runtime::files());
    let mut writer =
        service::Writer { package: &package, types: &mut types, names, files: BTreeMap::new() };
    let mut services = Vec::new();
    for group in groups(&api.operations) {
        let name = fields.unique(&exported(&group.name));
        services.push(writer.write(group, name.clone(), &name));
    }
    let mut files = writer.files;
    let (output, input): (Vec<_>, Vec<_>) =
        types.finish().into_iter().partition(|one| one.side == Side::Output);
    for (name, all) in [("types", output), ("params", input)] {
        files.extend(split(name, all, &package));
    }
    let client = client::Client { api, word: &word, package: &package, services: &services };
    let code = client.write(&mut types);
    files.insert("client.go".to_owned(), format!("{}{code}", text::HEADER));
    types.files.extend(api.oauth.as_ref().map(|_| "oauth.go"));
    let is_signed = api.credentials.iter().any(|one| matches!(one.auth, Auth::Aws(_)));
    types.files.extend(is_signed.then_some("aws.go"));
    if api.login.is_some() {
        types.files.extend(["browser_login.go", "login_callback.go"]);
    }
    files.extend(runtime::write(&package, &types.files));
    // A single word is the name of the folder too, as Go people expect.
    let module = if module.contains('/') { module } else { &package };
    files.extend(project::files(&client, module));
    files.into_iter().map(|(name, text)| (PathBuf::from(name), text)).collect()
}

fn split(name: &str, all: Vec<Declaration>, package: &str) -> Vec<(String, String)> {
    let is_long = all.iter().map(|one| one.code.len()).sum::<usize>() > LONG;
    let mut files: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for one in all {
        let letter = without_accents(&one.name).chars().next().map(|c| c.to_ascii_lowercase());
        let letter = letter.filter(char::is_ascii_lowercase).unwrap_or('x');
        let file = if is_long { format!("{name}_{letter}.go") } else { format!("{name}.go") };
        files.entry(file).or_default().push(one.code);
    }
    let write = |(name, all): (String, Vec<String>)| (name, text::file(package, &all.join("\n")));
    files.into_iter().map(write).collect()
}
