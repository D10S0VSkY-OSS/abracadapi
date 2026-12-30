//! The credentials that an API takes.

use std::collections::HashMap;

use serde_json::Value;

use crate::{Document, Operation, api, aws, parameter::text};

/// Where a credential goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Auth {
    /// A token, such as a JWT or the one that OAuth gives.
    Bearer,
    /// `user:password`
    Basic,
    Header(String),
    Query(String),
    Cookie(String),
    /// `KEY_ID:SECRET`, which signs each request for this service of AWS.
    Aws(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    /// Its name in the document.
    pub name: String,
    pub auth: Auth,
}

/// The client credentials flow: a program identifies itself, without a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuth {
    /// It may be relative to the address of the API.
    pub token_url: String,
    pub scopes: Vec<String>,
}

/// A person opens a page, says yes, and the program gets a token (the authorization code flow).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Login {
    /// The page and where its code is changed for a token.
    Pages { authorization_url: String, token_url: String, scopes: Vec<String> },
    /// The document that has both addresses (OpenID Connect).
    Discover(String),
}

impl Login {
    /// The page, the server of tokens and the document with both. What is not there is empty.
    pub fn places(&self) -> [&str; 3] {
        match self {
            Self::Pages { authorization_url, token_url, .. } => [authorization_url, token_url, ""],
            Self::Discover(url) => ["", "", url],
        }
    }
}

/// One credential per place, the most asked for first, and a bearer token when the
/// document mentions none: many public documents leave it out.
pub(crate) fn credentials(doc: &Document, operations: &[Operation]) -> Vec<Credential> {
    let mut votes: HashMap<&str, usize> = HashMap::new();
    for name in operations.iter().flat_map(|operation| &operation.credentials) {
        *votes.entry(name).or_default() += 1;
    }
    let mut found: Vec<(usize, Credential)> = Vec::new();
    for (name, scheme) in schemes(doc) {
        let Some(auth) = read(doc, name, &scheme) else { continue };
        let votes = votes.get(name).copied().unwrap_or_default();
        match found.iter_mut().find(|(_, old)| old.auth == auth) {
            Some((old, _)) => *old += votes,
            None => found.push((votes, Credential { name: name.to_owned(), auth })),
        }
    }
    // A bearer token goes before a user and password when both serve.
    found.sort_by_key(|(votes, one)| (std::cmp::Reverse(*votes), one.auth == Auth::Basic));
    if found.is_empty() {
        found.push((0, Credential { name: "token".to_owned(), auth: Auth::Bearer }));
    }
    found.into_iter().map(|(_, credential)| credential).collect()
}

fn schemes(doc: &Document) -> impl Iterator<Item = (&str, Value)> {
    let schemes = doc.root().pointer("/components/securitySchemes").and_then(Value::as_object);
    let all = schemes.into_iter().flatten();
    all.filter_map(|(name, scheme)| Some((name.as_str(), doc.resolve(scheme).ok()?.clone())))
}

/// Whether each request is signed for AWS.
pub(crate) fn is_signed(doc: &Document) -> bool {
    schemes(doc).any(|(_, scheme)| is_aws(&scheme))
}

fn is_aws(scheme: &Value) -> bool {
    text(scheme, "x-amazon-apigateway-authtype").eq_ignore_ascii_case("awsSigv4")
}

fn read(doc: &Document, key: &str, scheme: &Value) -> Option<Auth> {
    let name = text(scheme, "name");
    match scheme.get("type")?.as_str()? {
        "http" if text(scheme, "scheme").eq_ignore_ascii_case("basic") => Some(Auth::Basic),
        "http" | "oauth2" | "openIdConnect" => Some(Auth::Bearer),
        "apiKey" if is_aws(scheme) => {
            Some(Auth::Aws(aws::service(&api::base_url(doc).unwrap_or_default())))
        }
        "apiKey" if name.is_empty() => None,
        "apiKey" if is_bearer(key, &name, scheme) => Some(Auth::Bearer),
        "apiKey" => match scheme.get("in")?.as_str()? {
            "header" => Some(Auth::Header(name)),
            "query" => Some(Auth::Query(name)),
            "cookie" => Some(Auth::Cookie(name)),
            _ => None,
        },
        _ => None,
    }
}

/// Swagger 2.0 had no bearer tokens, so many documents declare them as a key in the
/// `Authorization` header and say what it is in words.
fn is_bearer(key: &str, name: &str, scheme: &Value) -> bool {
    let words = format!("{key} {}", text(scheme, "description")).to_lowercase();
    name.eq_ignore_ascii_case("authorization") && words.contains("bearer")
}

pub(crate) fn oauth(doc: &Document) -> Option<OAuth> {
    schemes(doc).find_map(|(_, scheme)| {
        let flow = scheme.pointer("/flows/clientCredentials")?;
        let token_url = Some(text(flow, "tokenUrl")).filter(|url| !url.is_empty())?;
        // Asking for every scope fails when the program has only some: the person chooses.
        let scopes = flow.get("scopes").and_then(Value::as_object);
        let scopes = scopes.into_iter().flat_map(|all| all.keys().cloned()).collect();
        Some(OAuth { token_url, scopes })
    })
}

pub(crate) fn login(doc: &Document) -> Option<Login> {
    schemes(doc).find_map(|(_, scheme)| {
        if text(&scheme, "type") == "openIdConnect" {
            let url = scheme.get("openIdConnectUrl")?.as_str()?;
            return Some(Login::Discover(url.to_owned()));
        }
        let flow = scheme.pointer("/flows/authorizationCode")?;
        let scopes = flow.get("scopes").and_then(Value::as_object);
        Some(Login::Pages {
            authorization_url: flow.get("authorizationUrl")?.as_str()?.to_owned(),
            token_url: flow.get("tokenUrl")?.as_str()?.to_owned(),
            scopes: scopes.into_iter().flat_map(|all| all.keys().cloned()).collect(),
        })
    })
}

/// The names of the credentials of an operation, or of the whole document.
pub(crate) fn asked(doc: &Document, operation: &Value) -> Vec<String> {
    let asked = operation.get("security").or_else(|| doc.root().get("security"));
    let asked = asked.and_then(Value::as_array).into_iter().flatten();
    asked.filter_map(Value::as_object).flat_map(|all| all.keys().cloned()).collect()
}
