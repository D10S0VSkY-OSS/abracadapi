//! Writes a Rust SDK from an OpenAPI document.

mod client;
mod docs;
mod layout;
mod login;
mod method;
mod names;
mod project;
mod resource;
mod text;
mod types;

use std::{collections::BTreeMap, path::PathBuf};

use abracadapi_plan::{groups, title};
use abracadapi_spec::Api;

/// The parts of the SDK that do not depend on the API.
const RUNTIME: [(&str, &str); 12] = [
    ("mod.rs", include_str!("../runtime/mod.rs")),
    ("call.rs", include_str!("../runtime/call.rs")),
    ("error.rs", include_str!("../runtime/error.rs")),
    ("events.rs", include_str!("../runtime/events.rs")),
    ("form.rs", include_str!("../runtime/form.rs")),
    ("oauth.rs", include_str!("../runtime/oauth.rs")),
    ("page.rs", include_str!("../runtime/page.rs")),
    ("response.rs", include_str!("../runtime/response.rs")),
    ("retry.rs", include_str!("../runtime/retry.rs")),
    ("settings.rs", include_str!("../runtime/settings.rs")),
    ("sign.rs", include_str!("../runtime/sign.rs")),
    ("values.rs", include_str!("../runtime/values.rs")),
];

/// The name of the package: the one asked for, or the title of the API.
pub fn package_name(api: &Api, asked: Option<&str>) -> String {
    names::package(title(&api.title, asked))
}

/// Every file of the SDK, by its path inside the output folder.
pub fn generate(api: &Api, package: &str) -> BTreeMap<PathBuf, String> {
    let mut types = types::Types::new(&api.document);
    let mut writer = resource::Writer {
        types: &mut types,
        files: names::of_client(),
        classes: names::Classes::of_types(),
        written: Vec::new(),
    };
    let mut scope = names::of_client();
    let groups = groups(&api.operations).into_iter();
    let resources: Vec<_> =
        groups.map(|group| writer.write(scope.unique(&group.name), group)).collect();
    let written = writer.written;
    let modules = modules(&written);
    let place = |(name, _, text)| (format!("src/resources/{name}.rs"), text);
    let mut files: BTreeMap<_, _> = written.into_iter().map(place).collect();
    let client = client::Client::new(api, package, &resources);
    files.insert("src/resources/mod.rs".to_owned(), modules);
    files.insert("src/client.rs".to_owned(), client.write());
    let types = types.finish();
    let is_recursive = types.iter().any(|(_, text)| text.contains("Box<"));
    files.insert("src/lib.rs".to_owned(), client.write_lib(is_recursive));
    files.extend(types.map(|(name, text)| (format!("src/{name}"), text)));
    let sign = client.is_signed().then_some(include_str!("../runtime/aws.rs"));
    files.extend(sign.map(|text| ("src/aws.rs".to_owned(), text.to_owned())));
    let login = api.login.iter().flat_map(|_| login::RUNTIME);
    files.extend(login.map(|(name, text)| (format!("src/{name}"), text.to_owned())));
    files.extend(RUNTIME.map(|(name, text)| (format!("src/http/{name}"), text.to_owned())));
    files.extend(project::files(api, &client, &resources));
    files.into_iter().map(|(name, text)| (PathBuf::from(name), text)).collect()
}

/// `mod.rs`, from the files with their types.
fn modules(files: &[(String, String, String)]) -> String {
    let mut all: Vec<_> = files.iter().map(|(name, class, _)| (name, class)).collect();
    all.sort_by_key(|(name, _)| layout::order(name));
    let files: String = all.iter().map(|(name, _)| format!("mod {name};\n")).collect();
    let uses: String =
        all.iter().map(|(name, class)| format!("pub use {name}::{class};\n")).collect();
    format!("//! The operations, by group.\n\n{files}\n{uses}")
}
