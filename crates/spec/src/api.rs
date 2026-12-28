use std::collections::HashMap;

use anyhow::{Result, bail};
use serde_json::Value;

use crate::{Document, Operation, parameter::text};

/// Where the credential goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Auth {
    Bearer,
    /// `user:password`
    Basic,
    Header(String),
    Query(String),
    Cookie(String),
}

#[derive(Debug, Clone)]
pub struct Api {
    pub title: String,
    pub version: String,
    pub description: String,
    /// The first server with its variables filled in. It may be relative.
    pub base_url: Option<String>,
    pub auth: Auth,
    pub operations: Vec<Operation>,
    /// What could not be read, in words for the person running the tool.
    pub warnings: Vec<String>,
    pub document: Document,
}

impl Api {
    pub fn new(document: Document) -> Result<Self> {
        let mut warnings = Vec::new();
        let mut operations = Operation::read_all(&document, &mut warnings);
        make_ids_unique(&mut operations);
        let info = document.root().get("info").cloned().unwrap_or_default();
        Ok(Self {
            title: text(&info, "title"),
            version: text(&info, "version"),
            description: text(&info, "description"),
            base_url: base_url(&document),
            auth: auth(&document),
            operations,
            warnings,
            document,
        })
    }

    /// Leaves only the operations with one of these tags, or all without tags, and
    /// takes out those that write unless they are allowed. Says how many it took out.
    pub fn narrow(&mut self, only: &[String], allow_write: bool) -> Result<usize> {
        if !only.is_empty() {
            self.operations.retain(|op| op.tags.iter().any(|tag| only.contains(tag)));
        }
        let total = self.operations.len();
        self.operations.retain(|operation| allow_write || operation.is_read_only());
        let hidden = total - self.operations.len();
        if self.operations.is_empty() {
            bail!(
                "there is nothing to offer: {hidden} operations are hidden because they \
                 write (--allow-write shows them)"
            );
        }
        Ok(hidden)
    }
}

/// Two operations with one id would hide each other: the second gets `_2`.
fn make_ids_unique(operations: &mut [Operation]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for operation in operations {
        let count = seen.entry(operation.id.clone()).or_default();
        *count += 1;
        if *count > 1 {
            operation.id = format!("{}_{count}", operation.id);
        }
    }
}

fn base_url(doc: &Document) -> Option<String> {
    let server = doc.root().get("servers")?.get(0)?;
    let mut url = server.get("url")?.as_str()?.to_owned();
    let variables = server.get("variables").and_then(Value::as_object);
    for (name, variable) in variables.into_iter().flatten() {
        let default = text(variable, "default");
        url = url.replace(&format!("{{{name}}}"), &default);
    }
    Some(url.trim_end_matches('/').to_owned()).filter(|url| !url.is_empty())
}

/// The first scheme that the document asks for, a bearer token before a user and
/// password. Bearer too when it asks for none: many public documents leave it out.
fn auth(doc: &Document) -> Auth {
    let schemes = doc.root().pointer("/components/securitySchemes").and_then(Value::as_object);
    let Some(schemes) = schemes else { return Auth::Bearer };
    let asked = doc.root().get("security").and_then(Value::as_array).into_iter().flatten();
    let asked = asked.filter_map(Value::as_object).flat_map(|option| option.keys());
    let candidates = asked.filter_map(|name| schemes.get(name)).chain(schemes.values());
    let found = candidates.filter_map(|scheme| read_scheme(doc.resolve(scheme).ok()?));
    let found: Vec<Auth> = found.collect();
    let bearer = found.contains(&Auth::Bearer) && found.first() == Some(&Auth::Basic);
    let first = found.into_iter().next().filter(|_| !bearer);
    first.unwrap_or(Auth::Bearer)
}

fn read_scheme(scheme: &Value) -> Option<Auth> {
    let name = text(scheme, "name");
    match scheme.get("type")?.as_str()? {
        "http" if text(scheme, "scheme").eq_ignore_ascii_case("basic") => Some(Auth::Basic),
        "http" | "oauth2" | "openIdConnect" => Some(Auth::Bearer),
        "apiKey" => match scheme.get("in")?.as_str()? {
            "header" => Some(Auth::Header(name)),
            "query" => Some(Auth::Query(name)),
            "cookie" => Some(Auth::Cookie(name)),
            _ => None,
        },
        _ => None,
    }
}
