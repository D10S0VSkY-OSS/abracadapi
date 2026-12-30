//! The login of a person with a browser, for the APIs that have one.

use abracadapi_spec::Login;

use crate::{layout::property, text::string};

/// The parts of the SDK that only these APIs need.
const RUNTIME: [(&str, &str); 2] = [
    ("browser", include_str!("../runtime/browser.ts")),
    ("callback", include_str!("../runtime/callback.ts")),
];

/// `login.ts`, which is imported apart because it does not work in a web page, and what it needs.
pub fn files(how: &Login, prefix: &str, base: &str) -> Vec<(String, String)> {
    let [authorization, token, discovery] = how.places();
    let names = [
        ("baseUrl", base),
        ("authorizationUrl", authorization),
        ("tokenUrl", token),
        ("discoveryUrl", discovery),
        ("prefix", prefix),
    ];
    let places: String =
        names.iter().map(|(name, value)| property(name, string(value), 1)).collect();
    let text = format!(
        "/** The login of a person with their browser. For Node, Bun or Deno, not for a web page. */\n\n\
         import {{\n\ttype BrowserLoginOptions,\n\ttype BrowserSession,\n\tlogin,\n\
         }} from \"./runtime/browser.js\";\n\n\
         export type {{ BrowserLoginOptions, BrowserSession }};\n\n\
         const PLACES = {{\n{places}}};\n\n\
         /** Opens the page of the API and waits until the person says yes, five minutes at most. The\n \
         * `token` of the session is the option `token` of the client. */\n\
         export function browserLogin(\n\toptions: BrowserLoginOptions = {{}},\n\
         ): Promise<BrowserSession> {{\n\treturn login(PLACES, options);\n}}\n"
    );
    let runtime = RUNTIME.map(|(name, text)| (format!("src/runtime/{name}.ts"), text.to_owned()));
    runtime.into_iter().chain([("src/login.ts".to_owned(), text)]).collect()
}
