//! Writes a Python SDK from an OpenAPI document.

mod classes;
mod client;
mod imports;
mod method;
mod names;
mod project;
mod resource;
mod text;

use std::{collections::BTreeMap, path::PathBuf};

use abracadapi_plan::{groups, title};
use abracadapi_spec::Api;

use classes::{Classes, Side};

/// The parts of the SDK that do not depend on the API.
const RUNTIME: [(&str, &str); 9] = [
    ("_async.py", include_str!("../runtime/_async.py")),
    ("_base.py", include_str!("../runtime/_base.py")),
    ("_errors.py", include_str!("../runtime/_errors.py")),
    ("_events.py", include_str!("../runtime/_events.py")),
    ("_oauth.py", include_str!("../runtime/_oauth.py")),
    ("_pages.py", include_str!("../runtime/_pages.py")),
    ("_responses.py", include_str!("../runtime/_responses.py")),
    ("_sync.py", include_str!("../runtime/_sync.py")),
    ("_values.py", include_str!("../runtime/_values.py")),
];

/// The name of the package: the one asked for, or the title of the API.
pub fn package_name(api: &Api, asked: Option<&str>) -> String {
    names::package(title(&api.title, asked))
}

/// Every file of the SDK, by its path inside the output folder.
pub fn generate(api: &Api, package: &str) -> BTreeMap<PathBuf, String> {
    let mut models = Classes::new(&api.document, Side::Output);
    let mut params = Classes::new(&api.document, Side::Input);
    let mut files = BTreeMap::new();
    let mut resources = Vec::new();
    let mut scope = names::of_client();
    for group in groups(&api.operations) {
        let (group, operations) = (scope.unique(&group.name), group.methods);
        let written = resource::write(&group, operations, &mut models, &mut params);
        files.insert(format!("{package}/resources/{group}.py"), written.text);
        resources.push(written.resource);
    }
    let client = client::Client::new(api, package, &resources);
    let own = [
        ("resources/__init__.py", "\"\"\"The operations, by group.\"\"\"\n".to_owned()),
        ("models.py", models.finish()),
        ("params.py", params.finish()),
        ("client.py", client.write()),
        ("__init__.py", client.write_init()),
        ("py.typed", String::new()),
    ];
    let sign = client.is_signed().then_some(include_str!("../runtime/_aws.py"));
    files.extend(sign.map(|text| (format!("{package}/_aws.py"), text.to_owned())));
    let runtime = RUNTIME.map(|(name, text)| (name, text.to_owned()));
    files.extend(
        own.into_iter().chain(runtime).map(|(name, text)| (format!("{package}/{name}"), text)),
    );
    files.extend(project::files(api, package, &client, &resources));
    files.into_iter().map(|(name, text)| (PathBuf::from(name), text)).collect()
}
