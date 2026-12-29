use abracadapi_spec::{BodyKind, Location, Operation};
use anyhow::{Context, Result, bail};
use reqwest::{
    RequestBuilder,
    header::CONTENT_TYPE,
    multipart::{Form, Part as FormPart},
};
use serde_json::{Map, Value};

use crate::{Arguments, BODY, encode};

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
    Parts(Vec<Part>),
}

/// A piece of a multipart body.
#[derive(Debug, PartialEq)]
pub enum Part {
    Text { name: String, value: String },
    File { name: String, file: String, bytes: Vec<u8> },
}

impl Payload {
    pub(crate) fn fill(&self, builder: RequestBuilder) -> RequestBuilder {
        match self {
            Self::None => builder,
            Self::Bytes { content_type, bytes } => {
                builder.header(CONTENT_TYPE, content_type).body(bytes.clone())
            }
            Self::Parts(parts) => {
                let add = |form: Form, part: &Part| match part {
                    Part::Text { name, value } => form.text(name.clone(), value.clone()),
                    Part::File { name, file, bytes } => {
                        let part = FormPart::bytes(bytes.clone()).file_name(file.clone());
                        form.part(name.clone(), part)
                    }
                };
                builder.multipart(parts.iter().fold(Form::new(), add))
            }
        }
    }
}

impl Request {
    pub fn new(
        operation: &Operation,
        arguments: &Arguments,
        given: &Map<String, Value>,
        allow_slashes: bool,
    ) -> Result<Self> {
        arguments.check(operation, given)?;
        let mut path = operation.path.clone();
        let (mut query, mut headers, mut cookies) = (Vec::new(), Vec::new(), Vec::new());
        for (name, parameter) in arguments.each(operation) {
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
        let payload = payload(operation, given)?;
        Ok(Self { method: operation.method.clone(), path, headers, payload })
    }
}

fn payload(operation: &Operation, given: &Map<String, Value>) -> Result<Payload> {
    let Some((body, value)) = operation.body.as_ref().zip(given.get(BODY)) else {
        return Ok(Payload::None);
    };
    if body.kind == BodyKind::Multipart {
        let part = |(name, value)| Part::Text { name, value };
        return Ok(Payload::Parts(encode::form(value)?.into_iter().map(part).collect()));
    }
    let bytes = encode::body(body.kind, value).context("body")?;
    Ok(Payload::Bytes { content_type: body.content_type.clone(), bytes })
}
