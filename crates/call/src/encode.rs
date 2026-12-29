//! Writes argument values the way the API expects them.

use abracadapi_spec::{BodyKind, Style};
use anyhow::{Result, bail};
use serde_json::Value;

/// The text of a simple value; lists and objects become JSON.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Everything but the unreserved characters of a URL as `%XX`.
pub fn percent(text: &str) -> String {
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

/// A value inside the path. It must stay one segment: `../admin` or `1/admin`
/// could reach an operation that is not on offer.
pub fn path_value(name: &str, value: &Value, allow_slashes: bool) -> Result<String> {
    let text = match value {
        Value::Array(items) => items.iter().map(plain).collect::<Vec<_>>().join(","),
        other => plain(other),
    };
    if text.is_empty() {
        bail!("{name} cannot be empty");
    }
    let mut segments = text.split(['/', '\\']);
    if segments.any(|segment| segment == "." || segment == "..") {
        bail!("{name} cannot contain `.` or `..` as a path segment");
    }
    if text.contains('\\') || (text.contains('/') && !allow_slashes) {
        bail!("{name} cannot contain a slash (the server allows it with --allow-path-slashes)");
    }
    Ok(text.split('/').map(percent).collect::<Vec<_>>().join("/"))
}

/// The `name=value` pairs of one parameter.
pub fn pairs(name: &str, value: &Value, style: Style) -> Vec<(String, String)> {
    let joined = |items: &[Value], separator: &str| {
        let text = items.iter().map(plain).collect::<Vec<_>>().join(separator);
        vec![(name.to_owned(), text)]
    };
    match (style, value) {
        (Style::Json, _) => vec![(name.to_owned(), value.to_string())],
        (Style::Deep, _) => {
            let mut out = Vec::new();
            nested(name, value, &mut out);
            out
        }
        (Style::Repeat, Value::Array(items)) => {
            items.iter().map(|item| (name.to_owned(), plain(item))).collect()
        }
        (Style::Repeat, Value::Object(map)) => {
            map.iter().map(|(key, item)| (key.clone(), plain(item))).collect()
        }
        (Style::Space, Value::Array(items)) => joined(items, " "),
        (Style::Pipe, Value::Array(items)) => joined(items, "|"),
        (_, Value::Array(items)) => joined(items, ","),
        _ => vec![(name.to_owned(), plain(value))],
    }
}

/// `a[b][0]=1`, with an index only where the list holds objects: `a[]=1`.
fn nested(name: &str, value: &Value, out: &mut Vec<(String, String)>) {
    match value {
        Value::Object(map) => {
            map.iter().for_each(|(key, item)| nested(&format!("{name}[{key}]"), item, out));
        }
        Value::Array(items) => items.iter().enumerate().for_each(|(position, item)| {
            let is_object = item.is_object() || item.is_array();
            let index = if is_object { position.to_string() } else { String::new() };
            nested(&format!("{name}[{index}]"), item, out);
        }),
        simple => out.push((name.to_owned(), plain(simple))),
    }
}

/// The pairs of a form body.
pub fn form(body: &Value) -> Result<Vec<(String, String)>> {
    let Some(map) = body.as_object() else { bail!("body must be an object") };
    Ok(map.iter().flat_map(|(name, value)| pairs(name, value, Style::Deep)).collect())
}

pub fn query_string(pairs: &[(String, String)]) -> String {
    let one = |(name, value): &(String, String)| format!("{}={}", percent(name), percent(value));
    pairs.iter().map(one).collect::<Vec<_>>().join("&")
}

/// The body as bytes, for every kind but multipart.
pub fn body(kind: BodyKind, value: &Value) -> Result<Vec<u8>> {
    Ok(match kind {
        BodyKind::Json => serde_json::to_vec(value)?,
        BodyKind::Form => query_string(&form(value)?).into_bytes(),
        BodyKind::Raw => plain(value).into_bytes(),
        BodyKind::Multipart => bail!("multipart bodies are built part by part"),
    })
}
