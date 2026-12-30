//! Writes a Python SDK from an OpenAPI document.

mod classes;
mod client;
mod imports;
mod login;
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
    let mut writer = resource::Writer {
        models: Classes::new(&api.document, Side::Output),
        params: Classes::new(&api.document, Side::Input),
        names: names::of_client(),
        files: Vec::new(),
    };
    let mut scope = names::of_client();
    let groups = groups(&api.operations).into_iter();
    let resources: Vec<_> =
        groups.map(|group| writer.write(scope.unique(&group.name), group)).collect();
    let resource::Writer { models, params, files, .. } = writer;
    let place = |(name, text)| (format!("{package}/resources/{name}.py"), text);
    let mut files: BTreeMap<_, _> = files.into_iter().map(place).collect();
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
    files.extend(api.login.iter().flat_map(|how| login::files(how, api, package)));
    let runtime = RUNTIME.map(|(name, text)| (name, text.to_owned()));
    files.extend(
        own.into_iter().chain(runtime).map(|(name, text)| (format!("{package}/{name}"), text)),
    );
    files.extend(project::files(api, package, &client, &resources));
    files.into_iter().map(|(name, text)| (PathBuf::from(name), text)).collect()
}
