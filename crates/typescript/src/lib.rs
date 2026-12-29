//! Writes a TypeScript SDK from an OpenAPI document.

use std::{collections::BTreeMap, path::PathBuf};

use api2sdk_plan::{groups, title};
use api2sdk_spec::Api;

/// The name of the package: the one asked for, or the title of the API.
pub fn package_name(api: &Api, asked: Option<&str>) -> String {
    title(&api.title, asked).to_owned()
}

/// Every file of the SDK, by its path inside the output folder.
pub fn generate(api: &Api, package: &str) -> BTreeMap<PathBuf, String> {
    let text = format!("{package}: {} groups\n", groups(&api.operations).len());
    BTreeMap::from([(PathBuf::from("README.md"), text)])
}
