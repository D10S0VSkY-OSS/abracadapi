//! `allOf`: several schemas that describe one value.

use serde_json::{Map, Value};

use super::{Field, Object, Type};
use crate::Document;

/// One object with the fields of every part, or the only part that is a type.
pub(super) fn read(
    doc: &Document,
    map: &Map<String, Value>,
    parts: &[Value],
    depth: usize,
) -> Type {
    // `[{$ref: Rule}, {description: ...}]` is a Rule: opening it would copy its fields
    // in each place, and those of the definitions inside.
    let parts: Vec<&Value> = parts.iter().filter(|part| !is_comment(part)).collect();
    if let ([only], false) = (parts.as_slice(), map.contains_key("properties")) {
        return super::read(doc, only, depth + 1);
    }
    let mut fields: Vec<Field> = Vec::new();
    let mut other = None;
    let parts = parts.into_iter().map(|part| read_part(doc, part, depth + 1));
    for part in parts.chain([Type::Object(Object { fields: super::own_fields(doc, map, depth) })]) {
        match part {
            Type::Object(object) => merge(&mut fields, object.fields),
            Type::Any => {}
            ty => other = other.or(Some(ty)),
        }
    }
    let required = map.get("required").and_then(Value::as_array).into_iter().flatten();
    for name in required.filter_map(Value::as_str) {
        fields
            .iter_mut()
            .filter(|field| field.name == name)
            .for_each(|field| field.required = true);
    }
    match other {
        Some(ty) if fields.is_empty() => ty,
        _ if fields.is_empty() => Type::Any,
        _ => Type::Object(Object { fields }),
    }
}

/// Whether the schema only talks about the value, without saying what it is.
fn is_comment(schema: &Value) -> bool {
    const WORDS: [&str; 12] = [
        "title",
        "description",
        "default",
        "example",
        "examples",
        "deprecated",
        "readOnly",
        "writeOnly",
        "xml",
        "externalDocs",
        "minLength",
        "maxLength",
    ];
    let is_word = |key: &String| WORDS.contains(&key.as_str()) || key.starts_with("x-");
    schema.as_object().is_some_and(|map| map.keys().all(is_word))
}

/// A part of `allOf` with its reference followed, because its fields are needed.
fn read_part(doc: &Document, part: &Value, depth: usize) -> Type {
    doc.resolve(part).map_or(Type::Any, |target| super::read(doc, target, depth))
}

fn merge(fields: &mut Vec<Field>, new: Vec<Field>) {
    for field in new {
        match fields.iter_mut().find(|old| old.name == field.name) {
            Some(old) => *old = Field { required: old.required || field.required, ..field },
            None => fields.push(field),
        }
    }
}
