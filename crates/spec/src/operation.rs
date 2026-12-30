use anyhow::{Context, Result};
use serde_json::Value;

use crate::{Body, Document, Name, Parameter, Reply, auth, names, parameter::text};

const METHODS: [&str; 7] = ["get", "head", "post", "put", "patch", "delete", "options"];

#[derive(Debug, Clone)]
pub struct Operation {
    /// `operationId`, or one made from the method and the path.
    pub id: String,
    /// The one that a person chose, if any.
    pub name: Option<Name>,
    pub method: String,
    pub path: String,
    pub summary: String,
    pub description: String,
    pub tags: Vec<String>,
    pub deprecated: bool,
    /// `security: []`: the operation needs no credential.
    pub public: bool,
    /// The names of the credentials that it accepts.
    pub credentials: Vec<String>,
    pub parameters: Vec<Parameter>,
    pub body: Option<Body>,
    pub reply: Reply,
}

impl Operation {
    /// Whether calling it changes nothing.
    pub fn is_read_only(&self) -> bool {
        matches!(self.method.as_str(), "GET" | "HEAD")
    }

    /// `GET /items/{}`: which operation it is, also in another version of the document.
    pub fn key(&self) -> String {
        names::key(&self.method, &self.path)
    }

    /// The part of the API it belongs to: its first tag, or the start of its path.
    pub fn area(&self) -> &str {
        let tag = self.tags.first().map(String::as_str);
        tag.or_else(|| fixed_parts(&self.path).first().copied()).unwrap_or("api")
    }

    /// Reads every operation; the ones that cannot be used become warnings.
    pub(crate) fn read_all(doc: &Document, warnings: &mut Vec<String>) -> Vec<Self> {
        let paths = doc.root().get("paths").and_then(Value::as_object);
        let mut found = Vec::new();
        for (path, item) in paths.into_iter().flatten() {
            // Joined to the address of the API, `@other.host/` would change the host.
            if !path.starts_with('/') {
                warnings.push(format!("{path:?} was left out: a path starts with /"));
                continue;
            }
            let item = match doc.resolve(item) {
                Ok(item) => item,
                Err(error) => {
                    warnings.push(format!("{path} was left out: {error:#}"));
                    continue;
                }
            };
            for method in METHODS {
                let Some(operation) = item.get(method) else { continue };
                match Self::read(doc, method, path, item, operation) {
                    Ok(operation) => found.push(operation),
                    Err(error) => warnings.push(format!("{method} {path} was left out: {error:#}")),
                }
            }
        }
        found
    }

    fn read(doc: &Document, method: &str, path: &str, item: &Value, op: &Value) -> Result<Self> {
        let id = text(op, "operationId");
        let tags = op.get("tags").and_then(Value::as_array).into_iter().flatten();
        Ok(Self {
            id: if id.is_empty() { id_from_path(method, path) } else { id },
            name: None,
            method: method.to_ascii_uppercase(),
            path: path.to_owned(),
            summary: text(op, "summary"),
            description: text(op, "description"),
            tags: tags.filter_map(Value::as_str).map(str::to_owned).collect(),
            deprecated: op.get("deprecated").and_then(Value::as_bool).unwrap_or(false),
            public: op.get("security").and_then(Value::as_array).is_some_and(Vec::is_empty),
            credentials: auth::asked(doc, op),
            parameters: parameters(doc, item, op)?,
            body: Body::read(doc, op).context("request body")?,
            reply: Reply::read(doc, op).context("responses")?,
        })
    }
}

/// The parameters of the path, replaced by those of the operation when they match.
fn parameters(doc: &Document, item: &Value, operation: &Value) -> Result<Vec<Parameter>> {
    let mut found: Vec<Parameter> = Vec::new();
    let sources = [item, operation].into_iter().filter_map(|holder| holder.get("parameters"));
    for value in sources.filter_map(Value::as_array).flatten() {
        let Some(new) = Parameter::read(doc, value)? else { continue };
        let same = |old: &Parameter| old.name == new.name && old.location == new.location;
        match found.iter_mut().find(|old| same(old)) {
            Some(old) => *old = new,
            None => found.push(new),
        }
    }
    Ok(found)
}

fn id_from_path(method: &str, path: &str) -> String {
    let words = path.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
    let mut id = method.to_owned();
    words.for_each(|word| {
        id.push('_');
        id.push_str(word);
    });
    id
}

/// The fixed parts of a path, without `api` and the version.
pub fn fixed_parts(path: &str) -> Vec<&str> {
    let parts = path.split('/').filter(|part| !part.is_empty() && !part.contains('{'));
    parts.skip_while(|part| *part == "api" || is_version(part)).collect()
}

/// `v1`, `v2.1`, `2015-03-31`
pub fn is_version(part: &str) -> bool {
    let number = part.strip_prefix('v').unwrap_or_default();
    let is_date = part.len() == 10
        && part.split('-').map(str::len).eq([4, 2, 2])
        && part.chars().all(|c| c.is_ascii_digit() || c == '-');
    is_date || number.starts_with(|c: char| c.is_ascii_digit())
}
