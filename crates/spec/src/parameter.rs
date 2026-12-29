use anyhow::{Result, bail};
use serde_json::Value;

use crate::{Document, auth};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Location {
    Path,
    Query,
    Header,
    Cookie,
}

/// How a list or an object is written in the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    /// The value as JSON text
    Json,
}

#[derive(Debug, Clone)]
pub struct Parameter {
    pub name: String,
    pub location: Location,
    pub required: bool,
    pub style: Style,
    pub description: String,
    pub schema: Value,
}

/// What the signature of AWS writes, so nobody gives it.
const OF_SIGNATURE: [&str; 7] = [
    "x-amz-algorithm",
    "x-amz-content-sha256",
    "x-amz-credential",
    "x-amz-date",
    "x-amz-security-token",
    "x-amz-signature",
    "x-amz-signedheaders",
];

impl Parameter {
    /// `None` for the headers that OpenAPI says to ignore.
    pub(crate) fn read(doc: &Document, value: &Value) -> Result<Option<Self>> {
        let value = doc.resolve(value)?;
        let Some(name) = value.get("name").and_then(Value::as_str) else {
            bail!("a parameter has no name")
        };
        let location = match value.get("in").and_then(Value::as_str) {
            Some("path") => Location::Path,
            Some("query") => Location::Query,
            Some("header") => Location::Header,
            Some("cookie") => Location::Cookie,
            other => bail!("parameter {name}: unknown location {other:?}"),
        };
        let ignored = ["accept", "content-type", "authorization"];
        let lower = name.to_ascii_lowercase();
        let is_ignored = ignored.contains(&lower.as_str())
            || (OF_SIGNATURE.contains(&lower.as_str()) && auth::is_signed(doc));
        if location == Location::Header && is_ignored {
            return Ok(None);
        }
        let content = value.get("content").and_then(Value::as_object);
        let content = content.and_then(|media| media.values().next());
        let schema = content.unwrap_or(value).get("schema").cloned();
        let required = value.get("required").and_then(Value::as_bool);
        Ok(Some(Self {
            name: name.to_owned(),
            location,
            required: location == Location::Path || required.unwrap_or(false),
            style: if content.is_some() { Style::Json } else { style(value, location) },
            description: text(value, "description"),
            schema: schema.unwrap_or(Value::Bool(true)),
        }))
    }
}

fn style(value: &Value, location: Location) -> Style {
    let style = value.get("style").and_then(Value::as_str);
    let form = matches!(location, Location::Query | Location::Cookie);
    let explode = value.get("explode").and_then(Value::as_bool);
    match (style, explode.unwrap_or(form)) {
        (Some("deepObject"), _) => Style::Deep,
        (Some("spaceDelimited"), false) => Style::Space,
        (Some("pipeDelimited"), false) => Style::Pipe,
        (_, true) if form => Style::Repeat,
        _ => Style::Comma,
    }
}

pub(crate) fn text(value: &Value, key: &str) -> String {
    let text = value.get(key).and_then(Value::as_str);
    text.unwrap_or_default().trim().to_owned()
}
