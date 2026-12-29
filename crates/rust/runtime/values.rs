//! Writes values the way the API expects them, and reads what it answers.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::{Error, Result};

pub(super) type Pairs = Vec<(String, String)>;

/// How a list or an object is written in the address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// `a=1&a=2`
    Repeat,
    /// `a=1,2`
    Comma,
    /// `a=1 2`
    Space,
    /// `a=1|2`
    Pipe,
    /// `a[b]=1`
    Deep,
    /// The value as JSON.
    Json,
}

pub(super) fn read<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|error| Error::Reply {
        reason: error.to_string(),
        body: String::from_utf8_lossy(body).into_owned(),
    })
}

fn to_value(value: &impl Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| Error::Invalid(error.to_string()))
}

pub(super) fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn joined(items: &[Value], separator: &str) -> String {
    items.iter().map(plain).collect::<Vec<_>>().join(separator)
}

/// One piece of a path: it cannot add others or go up.
pub fn segment(value: &impl Serialize) -> Result<String> {
    let text = match to_value(value)? {
        Value::Array(items) => joined(&items, ","),
        other => plain(&other),
    };
    if matches!(text.as_str(), "" | "." | "..") {
        return Err(Error::Invalid(format!("{text:?} is not valid in a path")));
    }
    Ok(percent(&text))
}

/// Everything but the unreserved characters of an address as `%XX`.
fn percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The `name=value` pairs of a parameter. `None` gives no pairs.
pub(super) fn pairs(name: &str, value: &impl Serialize, style: Style) -> Result<Pairs> {
    let one = |text: String| vec![(name.to_owned(), text)];
    Ok(match (to_value(value)?, style) {
        (Value::Null, _) => Vec::new(),
        (value, Style::Json) => one(value.to_string()),
        (value, Style::Deep) => {
            let mut out = Vec::new();
            nested(name.to_owned(), &value, &mut out);
            out
        }
        (Value::Object(map), _) => {
            let pairs = map.iter().map(|(key, item)| (key.clone(), plain(item)));
            pairs.collect()
        }
        (Value::Array(items), Style::Repeat) => {
            let pairs = items.iter().map(|item| (name.to_owned(), plain(item)));
            pairs.collect()
        }
        (Value::Array(items), Style::Space) => one(joined(&items, " ")),
        (Value::Array(items), Style::Pipe) => one(joined(&items, "|")),
        (Value::Array(items), Style::Comma) => one(joined(&items, ",")),
        (value, _) => one(plain(&value)),
    })
}

/// The fields of the object that a form sends.
pub(super) fn fields(body: &impl Serialize) -> Result<Pairs> {
    let Value::Object(map) = to_value(body)? else {
        return Err(Error::Invalid("the body is not an object".to_owned()));
    };
    let mut out = Vec::new();
    for (name, value) in map {
        nested(name, &value, &mut out);
    }
    Ok(out)
}

/// The text of a form. One that is already a text stays as it is.
pub(super) fn form_body(body: &impl Serialize) -> Result<String> {
    match to_value(body)? {
        Value::String(text) => Ok(text),
        other => Ok(form(fields(&other)?)),
    }
}

/// `a[b][0][c]=1`, with a number only where the list holds objects: `a[]=1`.
fn nested(name: String, value: &Value, out: &mut Pairs) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                nested(format!("{name}[{key}]"), item, out);
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                let is_whole = !item.is_object() && !item.is_array();
                let index = if is_whole {
                    String::new()
                } else {
                    index.to_string()
                };
                nested(format!("{name}[{index}]"), item, out);
            }
        }
        simple => out.push((name, plain(simple))),
    }
}

/// `a=1&b=2`
pub(super) fn form<K: AsRef<str>, V: AsRef<str>>(pairs: Vec<(K, V)>) -> String {
    let pairs = pairs.iter();
    let pairs = pairs.map(|(name, value)| [name.as_ref(), value.as_ref()].map(percent).join("="));
    pairs.collect::<Vec<_>>().join("&")
}

/// Whether the field of an object has one of these values, or is not there. It tells
/// apart the options of a union.
pub fn agrees(value: &Value, field: &str, options: &[&str]) -> bool {
    let field = value.get(field).and_then(Value::as_str);
    field.is_none_or(|text| options.contains(&text))
}
