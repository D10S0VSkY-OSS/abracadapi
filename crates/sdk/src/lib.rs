//! Writes a Python SDK from an OpenAPI document.

mod classes;
mod client;
mod imports;
mod method;
mod names;
mod naming;
mod project;
mod resource;
mod text;

use std::{collections::BTreeMap, path::PathBuf};

use api2sdk_spec::Api;

use classes::{Classes, Side};

/// The parts of the SDK that do not depend on the API.
const RUNTIME: [(&str, &str); 7] = [
    ("_async.py", include_str!("../runtime/_async.py")),
    ("_base.py", include_str!("../runtime/_base.py")),
    ("_errors.py", include_str!("../runtime/_errors.py")),
    ("_events.py", include_str!("../runtime/_events.py")),
    ("_pages.py", include_str!("../runtime/_pages.py")),
    ("_sync.py", include_str!("../runtime/_sync.py")),
    ("_values.py", include_str!("../runtime/_values.py")),
];

/// The name of the package: the one asked for, or the title of the API.
pub fn package_name(api: &Api, asked: Option<&str>) -> String {
    let title = api.title.to_ascii_lowercase();
    let short = title.trim_end_matches(" api").trim_end_matches(" rest");
    let name = asked.unwrap_or(short);
    // A title in another alphabet leaves nothing for a name.
    let name = if name.contains(|c: char| c.is_ascii_alphabetic()) { name } else { "my_api" };
    names::package(name)
}

/// Every file of the SDK, by its path inside the output folder.
pub fn generate(api: &Api, package: &str) -> BTreeMap<PathBuf, String> {
    let mut models = Classes::new(&api.document, Side::Output);
    let mut params = Classes::new(&api.document, Side::Input);
    let mut files = BTreeMap::new();
    let mut resources = Vec::new();
    for (group, operations) in naming::groups(&api.operations) {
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
    let runtime = RUNTIME.map(|(name, text)| (name, text.to_owned()));
    files.extend(
        own.into_iter().chain(runtime).map(|(name, text)| (format!("{package}/{name}"), text)),
    );
    files.extend(project::files(api, package, &client, &resources));
    files.into_iter().map(|(name, text)| (PathBuf::from(name), text)).collect()
}
