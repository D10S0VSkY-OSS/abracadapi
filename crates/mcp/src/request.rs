use anyhow::{Context, Result, bail};
use api2sdk_spec::{BodyKind, Location};
use serde_json::{Map, Value};

use crate::{arguments::BODY, catalog::Entry, encode};

/// A request ready to send, without the credential.
#[derive(Debug, PartialEq)]
pub struct Request {
    pub method: String,
    /// The path and the query, already escaped.
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub payload: Payload,
}

#[derive(Debug, PartialEq)]
pub enum Payload {
    None,
    Bytes { content_type: String, bytes: Vec<u8> },
    Parts(Vec<(String, String)>),
}

impl Request {
    pub fn new(entry: &Entry, given: &Map<String, Value>, allow_slashes: bool) -> Result<Self> {
        let operation = &entry.operation;
        entry.arguments.check(operation, given)?;
        let mut path = operation.path.clone();
        let (mut query, mut headers, mut cookies) = (Vec::new(), Vec::new(), Vec::new());
        for (name, parameter) in entry.arguments.each(operation) {
            let Some(value) = given.get(name).filter(|value| !value.is_null()) else { continue };
            let pairs = || encode::pairs(&parameter.name, value, parameter.style);
            match parameter.location {
                Location::Path => {
                    let text = encode::path_value(name, value, allow_slashes)?;
                    path = path.replace(&format!("{{{}}}", parameter.name), &text);
                }
                Location::Query => query.extend(pairs()),
                Location::Header => headers.extend(pairs()),
                Location::Cookie => cookies.extend(pairs()),
            }
        }
        if path.contains('{') {
            bail!("the path {path} has a value that the document does not declare");
        }
        if !query.is_empty() {
            path = format!("{path}?{}", encode::query_string(&query));
        }
        if !cookies.is_empty() {
            let one =
                |(name, value): &(String, String)| format!("{name}={}", encode::percent(value));
            let cookies: Vec<String> = cookies.iter().map(one).collect();
            headers.push(("cookie".to_owned(), cookies.join("; ")));
        }
        let payload = payload(entry, given)?;
        Ok(Self { method: operation.method.clone(), path, headers, payload })
    }
}

fn payload(entry: &Entry, given: &Map<String, Value>) -> Result<Payload> {
    let Some((body, value)) = entry.operation.body.as_ref().zip(given.get(BODY)) else {
        return Ok(Payload::None);
    };
    if body.kind == BodyKind::Multipart {
        return Ok(Payload::Parts(encode::form(value)?));
    }
    let bytes = encode::body(body.kind, value).context("body")?;
    Ok(Payload::Bytes { content_type: body.content_type.clone(), bytes })
}
