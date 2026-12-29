//! The options of a client that carry a credential.

use abracadapi_spec::{Api, Auth};

use crate::{Scope, snake};

pub struct Named<'a> {
    /// `token` for the first one, and its name in the document for the rest.
    pub name: String,
    pub auth: &'a Auth,
}

/// The credentials of a client. The first is always `token`; the rest are optional,
/// and a client sends all those that it has.
pub fn credentials(api: &Api) -> Vec<Named<'_>> {
    let options = ["base_url", "timeout", "max_retries", "headers", "client", "http_client"];
    let of_oauth = ["client_id", "client_secret", "scopes", "token_url"];
    let mut scope = Scope::new(&[&options, &of_oauth, &["idempotency_header"]]);
    let mut all = Vec::new();
    for (at, credential) in api.credentials.iter().enumerate() {
        let name = if at == 0 { "token".to_owned() } else { snake(&credential.name) };
        all.push(Named { name: scope.unique(&name), auth: &credential.auth });
    }
    all
}

/// The environment variable of an option: `SHOP_CLIENT_ID`.
pub fn variable(package: &str, option: &str) -> String {
    let clean = |c: char| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' };
    format!("{package}_{option}").chars().map(clean).collect()
}
