//! The login of a person with a browser, for the APIs that have one.

use abracadapi_plan::variable;
use abracadapi_spec::{Api, Login};

use crate::text::string;

/// The module that does it, and another with what it has to know of the API.
pub fn files(how: &Login, api: &Api, package: &str) -> [(String, String); 2] {
    let [authorization, token, discovery] = how.places();
    let base = api.base_url.as_deref().unwrap_or_default();
    let [id, secret] = ["client_id", "client_secret"].map(|option| variable(package, option));
    let names = [
        ("BASE_URL", base),
        ("AUTHORIZATION_URL", authorization),
        ("TOKEN_URL", token),
        ("DISCOVERY_URL", discovery),
        ("CLIENT_ID", &id),
        ("CLIENT_SECRET", &secret),
    ];
    let lines: String =
        names.iter().map(|(name, value)| format!("{name}: str = {}\n", string(value))).collect();
    let about = "\"\"\"Where a person logs in, and the variables of the application.\"\"\"\n\n";
    [
        (format!("{package}/_browser.py"), include_str!("../runtime/_browser.py").to_owned()),
        (format!("{package}/_login.py"), format!("{about}{lines}")),
    ]
}
