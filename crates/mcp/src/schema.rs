//! The JSON Schema of the arguments of a tool.

use std::collections::BTreeSet;

use api2sdk_spec::{Document, component_name};
use serde_json::{Map, Value, json};

use crate::{arguments::BODY, catalog::Entry};

/// Longer texts are cut: the agent pays for every word.
const DESCRIPTION: usize = 300;
/// Keywords of OpenAPI that mean nothing to the agent.
const NOISE: [&str; 6] =
    ["example", "examples", "externalDocs", "xml", "discriminator", "deprecated"];

pub fn of_arguments(doc: &Document, entry: &Entry) -> Map<String, Value> {
    let mut names = BTreeSet::new();
    let mut properties = Map::new();
    let mut required = Vec::new();
    for (name, parameter) in entry.arguments.each(&entry.operation) {
        let mut schema = clean(&parameter.schema, &mut names);
        if let (Some(map), false) = (schema.as_object_mut(), parameter.description.is_empty()) {
            map.insert("description".to_owned(), shorten(&parameter.description).into());
        }
        properties.insert(name.to_owned(), schema);
        required.extend(parameter.required.then(|| Value::from(name)));
    }
    if let Some(body) = &entry.operation.body {
        properties.insert(BODY.to_owned(), clean(&body.schema, &mut names));
        required.extend(body.required.then(|| Value::from(BODY)));
    }
    let mut schema = Map::new();
    schema.insert("type".to_owned(), "object".into());
    schema.insert("properties".to_owned(), properties.into());
    if !required.is_empty() {
        schema.insert("required".to_owned(), required.into());
    }
    let definitions = definitions(doc, names);
    if !definitions.is_empty() {
        schema.insert("$defs".to_owned(), definitions.into());
    }
    schema
}

/// The definitions that the arguments use, each one once.
fn definitions(doc: &Document, mut pending: BTreeSet<String>) -> Map<String, Value> {
    let mut found = Map::new();
    while let Some(name) = pending.pop_first() {
        if found.contains_key(&name) {
            continue;
        }
        let pointer = format!("#/components/schemas/{}", escape(&name));
        let schema = doc.lookup(&pointer).cloned().unwrap_or(Value::Bool(true));
        found.insert(name, clean(&schema, &mut pending));
    }
    found
}

fn escape(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

/// OpenAPI 3.0 as plain JSON Schema, noting the definitions it mentions.
fn clean(schema: &Value, names: &mut BTreeSet<String>) -> Value {
    let Some(map) = schema.as_object() else { return schema.clone() };
    if let Some(reference) = map.get("$ref").and_then(Value::as_str) {
        let Some(name) = component_name(reference) else { return json!({}) };
        let reference = format!("#/$defs/{}", escape(&name));
        names.insert(name);
        return json!({ "$ref": reference });
    }
    let mut out = Map::new();
    for (key, value) in map {
        let keep = !NOISE.contains(&key.as_str()) && !key.starts_with("x-") && key != "nullable";
        if keep {
            out.insert(key.clone(), clean_keyword(key, value, names));
        }
    }
    fix_bounds(&mut out);
    if map.get("nullable") == Some(&Value::Bool(true)) { nullable(out) } else { out.into() }
}

fn clean_keyword(key: &str, value: &Value, names: &mut BTreeSet<String>) -> Value {
    match (key, value) {
        ("properties" | "patternProperties" | "$defs", Value::Object(map)) => {
            let each = map.iter().map(|(name, schema)| (name.clone(), clean(schema, names)));
            Value::Object(each.collect())
        }
        ("items" | "additionalProperties" | "not", _) => clean(value, names),
        ("allOf" | "anyOf" | "oneOf" | "prefixItems", Value::Array(all)) => {
            all.iter().map(|schema| clean(schema, names)).collect()
        }
        ("description", Value::String(text)) => shorten(text).into(),
        _ => value.clone(),
    }
}

/// `exclusiveMinimum: true` of 3.0 is a number in JSON Schema.
fn fix_bounds(map: &mut Map<String, Value>) {
    for (flag, bound) in [("exclusiveMinimum", "minimum"), ("exclusiveMaximum", "maximum")] {
        let Some(exclusive) = map.get(flag).and_then(Value::as_bool) else { continue };
        map.remove(flag);
        let limit = exclusive.then(|| map.remove(bound)).flatten();
        limit.and_then(|limit| map.insert(flag.to_owned(), limit));
    }
}

fn nullable(mut map: Map<String, Value>) -> Value {
    if let Some(Value::Array(values)) = map.get_mut("enum")
        && !values.contains(&Value::Null)
    {
        values.push(Value::Null);
    }
    match map.get("type").cloned() {
        Some(Value::String(name)) => {
            map.insert("type".to_owned(), json!([name, "null"]));
            map.into()
        }
        _ => json!({ "anyOf": [map, { "type": "null" }] }),
    }
}

pub fn shorten(text: &str) -> String {
    if text.len() <= DESCRIPTION {
        return text.to_owned();
    }
    let cut = text.get(..text.floor_char_boundary(DESCRIPTION)).unwrap_or_default();
    let cut = cut.rsplit_once(char::is_whitespace).map_or(cut, |(start, _)| start);
    format!("{cut}…")
}
