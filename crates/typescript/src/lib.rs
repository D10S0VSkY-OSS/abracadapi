//! Writes a TypeScript SDK from an OpenAPI document.

mod checks;
mod client;
mod layout;
mod login;
mod method;
mod names;
mod project;
mod resource;
mod shape;
mod text;
mod types;

use std::{collections::BTreeMap, path::PathBuf};

use abracadapi_plan::{Group, Scope, camel, groups, pascal, title};
use abracadapi_spec::Api;

use checks::Checks;
use client::Client;
use resource::Resource;
use types::{Side, Types};

/// The parts of the SDK that do not depend on the API.
const RUNTIME: [(&str, &str); 10] = [
    ("connection", include_str!("../runtime/connection.ts")),
    ("errors", include_str!("../runtime/errors.ts")),
    ("events", include_str!("../runtime/events.ts")),
    ("exchange", include_str!("../runtime/exchange.ts")),
    ("oauth", include_str!("../runtime/oauth.ts")),
    ("pages", include_str!("../runtime/pages.ts")),
    ("request", include_str!("../runtime/request.ts")),
    ("retry", include_str!("../runtime/retry.ts")),
    ("settings", include_str!("../runtime/settings.ts")),
    ("values", include_str!("../runtime/values.ts")),
];

/// The name of the package: the one asked for, or the title of the API.
pub fn package_name(api: &Api, asked: Option<&str>) -> String {
    names::package(title(&api.title, asked))
}

/// Every file of the SDK, by its path inside the output folder.
pub fn generate(api: &Api, package: &str) -> BTreeMap<PathBuf, String> {
    write(api, package, None)
}

/// The same, and the SDK checks the answers while the program runs.
pub fn generate_checked(api: &Api, package: &str) -> BTreeMap<PathBuf, String> {
    write(api, package, Some(Checks::default()))
}

fn write(api: &Api, package: &str, checks: Option<Checks>) -> BTreeMap<PathBuf, String> {
    let mut scope = names::of_types();
    let class = scope.unique(&pascal(package.rsplit('/').next().unwrap_or(package)));
    scope.unique(&format!("{class}Options"));
    let mut types = Types::new(&api.document, scope);
    types.checks = checks;
    let (mut attributes, mut names) = (names::of_class(), Scope::default());
    let new = |group: Group<'_>| {
        let attribute = attributes.unique(&camel(&group.name));
        Resource::new(attribute, group, &mut names, &mut types)
    };
    let resources: Vec<Resource> = groups(&api.operations).into_iter().map(new).collect();
    let client = Client::new(api, class, package);
    let (inputs, models) = (types.file(Side::Input), types.file(Side::Output));

    let index = client.index(&resources, inputs.is_some(), models.is_some());
    let mut files = BTreeMap::from([
        ("src/client.ts".to_owned(), client.write(&resources, types.checks.is_some())),
        ("src/index.ts".to_owned(), index),
    ]);
    files.extend(inputs.map(|text| ("src/inputs.ts".to_owned(), text)));
    files.extend(models.map(|text| ("src/models.ts".to_owned(), text)));
    let sign = client.is_signed().then_some(include_str!("../runtime/aws.ts"));
    files.extend(sign.map(|text| ("src/runtime/aws.ts".to_owned(), text.to_owned())));
    if let Some(checks) = &types.checks {
        files.insert("src/checks.ts".to_owned(), checks.write());
        let check = include_str!("../runtime/check.ts").to_owned();
        files.insert("src/runtime/check.ts".to_owned(), check);
    }
    files.extend(RUNTIME.map(|(name, text)| (format!("src/runtime/{name}.ts"), text.to_owned())));
    files.extend(project::files(api, package, &client, &resources, types.checks.is_some()));
    files.extend(client.login());
    let all = resources.iter().flat_map(Resource::all);
    files.extend(all.map(|one| (format!("src/resources/{}.ts", one.file), one.text.clone())));
    files.into_iter().map(|(name, text)| (PathBuf::from(name), text)).collect()
}
