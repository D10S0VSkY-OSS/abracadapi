use std::collections::HashMap;

use anyhow::{Result, bail};
use serde_json::Value;

use crate::{Credential, Document, Login, OAuth, Operation, auth, parameter::text};

#[derive(Debug, Clone)]
pub struct Api {
    pub title: String,
    pub version: String,
    pub description: String,
    /// The first server with its variables filled in. Nothing when it has no host.
    pub base_url: Option<String>,
    /// The credentials that it takes. The first one is the most used.
    pub credentials: Vec<Credential>,
    /// Where to change an identifier and a secret for the first credential.
    pub oauth: Option<OAuth>,
    /// How a person gets a token with a browser.
    pub login: Option<Login>,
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
            credentials: auth::credentials(&document, &operations),
            oauth: auth::oauth(&document),
            login: auth::login(&document),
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

/// The first server, over `https` when it is there too: a credential may travel to it.
pub(crate) fn base_url(doc: &Document) -> Option<String> {
    let servers = doc.root().get("servers")?.as_array()?;
    let url = |server: &Value| Some(server.get("url")?.as_str()?.to_owned());
    let first = servers.first()?;
    let safe = url(first)?.strip_prefix("http://").map(|rest| format!("https://{rest}"));
    let server = servers.iter().find(|one| safe.is_some() && url(one) == safe).unwrap_or(first);
    let mut url = url(server)?;
    let variables = server.get("variables").and_then(Value::as_object);
    for (name, variable) in variables.into_iter().flatten() {
        let default = text(variable, "default");
        url = url.replace(&format!("{{{name}}}"), &default);
    }
    Some(url.trim_end_matches('/').to_owned()).filter(|url| url.contains("://"))
}
