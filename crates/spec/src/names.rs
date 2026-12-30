//! The names that a person chooses for the methods, in the format of `stainless.yml`: who comes
//! from there keeps the names, and there is one format instead of two.

use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::{Api, without_accents, yaml};

/// Where a method goes: its group, after those that it is in, and its own name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub groups: Vec<String>,
    pub method: String,
}

impl Api {
    /// Gives the operations the names of this file:
    ///
    /// ```yaml
    /// resources:
    ///   customers:
    ///     methods:
    ///       find: get /v1/customers/{id}
    /// ```
    ///
    /// The other keys are ignored. Gives back what it could not use, in words for a person.
    pub fn rename(&mut self, text: &str) -> Result<Vec<String>> {
        let root = yaml::parse(text).context("the names are not valid YAML")?;
        let Some(resources) = root.get("resources").and_then(Value::as_object) else {
            bail!("the names go inside `resources`");
        };
        let mut found = Found::default();
        for (name, resource) in resources {
            found.read(&[name], resource);
        }
        for operation in &mut self.operations {
            operation.name = found.names.remove(&operation.key());
        }
        let mut rest: Vec<_> = found.names.into_keys().collect();
        rest.sort_unstable();
        let gone =
            rest.into_iter().map(|key| format!("{key} has a name and is not in the document"));
        found.warnings.extend(gone);
        Ok(found.warnings)
    }
}

#[derive(Default)]
struct Found {
    /// By method and path.
    names: HashMap<String, Name>,
    warnings: Vec<String>,
}

impl Found {
    fn read(&mut self, groups: &[&str], resource: &Value) {
        let inside = |key| resource.get(key).and_then(Value::as_object).into_iter().flatten();
        for (name, method) in inside("methods") {
            self.add(groups, name, method);
        }
        for (name, resource) in inside("subresources") {
            self.read(&[groups, &[name]].concat(), resource);
        }
    }

    fn add(&mut self, groups: &[&str], method: &str, value: &Value) {
        let endpoint = value.as_str().or_else(|| value.get("endpoint")?.as_str());
        let place = endpoint.and_then(|text| text.trim().split_once(char::is_whitespace));
        let mut warn = |why| {
            let group = groups.join(".");
            self.warnings.push(format!("the name {group}.{method} was left out: {why}"));
        };
        let Some((verb, path)) = place else {
            return warn("it does not say its operation, as in `get /items`");
        };
        // `$client` is the client itself, which has no methods of its own here.
        let is_name = |text: &str| {
            !text.starts_with('$')
                && without_accents(text).contains(|c: char| c.is_ascii_alphabetic())
        };
        if !groups.iter().chain([&method]).all(|name| is_name(name)) {
            return warn("the SDKs cannot have it");
        }
        let name = Name {
            groups: groups.iter().map(|&name| name.to_owned()).collect(),
            method: method.to_owned(),
        };
        let key = key(verb, path.trim());
        if self.names.contains_key(&key) {
            return warn("its operation already has a name");
        }
        self.names.insert(key, name);
    }
}

/// `GET /items/{}`: the name of a value in the path does not matter.
pub(crate) fn key(method: &str, path: &str) -> String {
    let mut key = format!("{} ", method.to_ascii_uppercase());
    for (at, part) in path.split('{').enumerate() {
        let fixed = part.split_once('}').filter(|_| at > 0);
        key += &fixed.map_or(part.to_owned(), |(_, rest)| format!("{{}}{rest}"));
    }
    key
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{Api, Document};

    #[test]
    fn only_operations_that_exist_get_a_name() {
        let paths = json!({ "/a/{x}": { "get": {} }, "/b": { "get": {} } });
        let document = Document::from_value(json!({ "openapi": "3.1.0", "paths": paths }));
        let mut api = Api::new(document.unwrap()).unwrap();
        let names = "resources:
  r: { methods: { one: 'GET /a/{y}', two: 'get /a/{z}', three: get /c } }
  $client: { methods: { b: get /b } }";
        let warnings = api.rename(names).unwrap();
        let name = |at: usize| Some(api.operations.get(at)?.name.as_ref()?.method.as_str());
        assert_eq!((name(0), name(1)), (Some("one"), None));
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert!(api.rename("methods: {}").is_err());
    }
}
