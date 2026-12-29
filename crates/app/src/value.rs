//! From what a person writes to what the API takes.

use std::{fs, io::Read, path::Path};

use abracadapi_spec::{Document, Type};
use anyhow::{Context, Result, bail};
use serde_json::Value;

/// `@photo.png` is the content of a file, and `-` is the standard input.
pub fn bytes(text: &str) -> Result<Vec<u8>> {
    if text == "-" {
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes)?;
        return Ok(bytes);
    }
    match text.strip_prefix('@') {
        Some(path) => fs::read(path).with_context(|| format!("cannot read {path}")),
        None => Ok(text.as_bytes().to_vec()),
    }
}

/// The name that a file has in a form.
pub fn file_name(text: &str) -> String {
    let name = Path::new(text.trim_start_matches('@')).file_name();
    name.map_or_else(|| "file".to_owned(), |name| name.to_string_lossy().into_owned())
}

/// The values of an option: one, or several when it takes a list.
pub fn read(doc: &Document, ty: &Type, texts: &[&str]) -> Result<Value> {
    let ty = open(doc, ty);
    if let (Some(item), false) = (item(&ty), matches!(texts, [one] if one.starts_with('['))) {
        return texts.iter().map(|text| one(doc, item, text)).collect();
    }
    one(doc, &ty, texts.first().copied().unwrap_or_default())
}

/// Whether the option may be repeated.
pub fn is_list(doc: &Document, ty: &Type) -> bool {
    item(&open(doc, ty)).is_some()
}

pub fn is_file(doc: &Document, ty: &Type) -> bool {
    match open(doc, ty) {
        Type::Bytes => true,
        Type::List(item) => open(doc, &item) == Type::Bytes,
        _ => false,
    }
}

fn item(ty: &Type) -> Option<&Type> {
    match ty {
        Type::List(item) => Some(item),
        Type::Union(all) => all.iter().find_map(item),
        _ => None,
    }
}

/// What a name stands for.
pub fn open(doc: &Document, ty: &Type) -> Type {
    let mut ty = ty.clone();
    // A name may stand for another, and in a wrong document for itself.
    for _ in 0..8 {
        let Type::Named(name) = &ty else { break };
        let Some(schema) = doc.component(name) else { return Type::Any };
        ty = Type::read(doc, schema);
    }
    ty
}

fn one(doc: &Document, ty: &Type, text: &str) -> Result<Value> {
    let json = || serde_json::from_str::<Value>(text);
    let wrong = |what: &str| format!("{text:?} is not {what}");
    match open(doc, ty) {
        Type::Text | Type::DateTime | Type::Date | Type::Bytes => Ok(text.into()),
        Type::Int => json().ok().filter(is_whole).with_context(|| wrong("a whole number")),
        Type::Float => json().ok().filter(Value::is_number).with_context(|| wrong("a number")),
        Type::Bool => json().ok().filter(Value::is_boolean).with_context(|| wrong("true or false")),
        Type::Null => json().ok().filter(Value::is_null).with_context(|| wrong("null")),
        // Not refused: the API may know values that its document does not list.
        Type::Literal(values) => {
            let parsed = json().ok();
            let same =
                |value: &&Value| value.as_str() == Some(text) || Some(*value) == parsed.as_ref();
            Ok(values.iter().find(same).cloned().unwrap_or_else(|| text.into()))
        }
        Type::Union(all) => {
            let is_text = |ty: &Type| matches!(open(doc, ty), Type::Text | Type::Literal(_));
            let (texts, others): (Vec<&Type>, Vec<&Type>) = all.iter().partition(|ty| is_text(ty));
            let mut all = others.into_iter().chain(texts);
            let found = all.find_map(|ty| one(doc, ty, text).ok());
            found.with_context(|| wrong("any of the values that this takes"))
        }
        Type::Any => Ok(json().unwrap_or_else(|_| text.into())),
        Type::List(_) => json().ok().filter(Value::is_array).with_context(|| wrong("a JSON list")),
        Type::Object(_) | Type::Map(_) | Type::Named(_) => {
            let Ok(value) = json() else { bail!("{}", wrong("JSON, as in '{\"name\": \"a\"}'")) };
            if value.is_object() { Ok(value) } else { bail!("{}", wrong("a JSON object")) }
        }
    }
}

fn is_whole(value: &Value) -> bool {
    value.is_i64() || value.is_u64()
}
