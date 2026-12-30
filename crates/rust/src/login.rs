//! The login of a person with a browser, for the APIs that have one.

use abracadapi_plan::variable;
use abracadapi_spec::Login;

use crate::{layout, text::string};

/// The parts of the SDK that only these APIs need.
pub const RUNTIME: [(&str, &str); 2] = [
    ("browser.rs", include_str!("../runtime/browser.rs")),
    ("flow.rs", include_str!("../runtime/flow.rs")),
];

/// The function of the client that starts it. `base` is empty when the document does not say
/// where the API is.
pub fn write(how: &Login, package: &str, base: &str) -> String {
    let names = ["authorization", "token", "discovery"].into_iter().zip(how.places());
    let places: String =
        names.map(|(name, value)| layout::field(12, name, &string(value))).collect();
    let [id, secret] = ["client_id", "client_secret"].map(|option| variable(package, option));
    format!(
        "
    /// Asks a person for a token with their browser, in a program that runs on their machine.
    /// The application is the one of `client_id`, or of the variable `{id}`.
    pub fn browser_login() -> BrowserLogin {{
        let places = Places {{
{places}        }};
{}    }}
",
        layout::call(
            8,
            "BrowserLogin::new",
            &["places".to_owned(), string(base), string(&id), string(&secret)],
            ""
        ),
    )
}
