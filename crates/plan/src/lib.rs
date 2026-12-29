//! What every generator decides in the same way: groups, methods, arguments, answers
//! and credentials. Each language only writes it.

mod case;
mod credentials;
mod method;
mod naming;
mod scope;

pub use case::{camel, is_letter, pascal, snake};
pub use credentials::{Named as NamedCredential, credentials, variable};
pub use method::{Argument, Method, Place, Reply, fields_of};
pub use naming::{Group, Named, groups};
pub use scope::Scope;

/// `AGENTS.md` of an SDK: what a coding agent has to know before it uses it. `find` says how to
/// find an operation, and `check` is the command that checks the code.
pub fn guide(find: &str, check: &str, variable: &str) -> String {
    format!(
        "# For coding agents\n\n\
         - abracadapi writes this folder from an OpenAPI document. Never edit these files: the next\n  \
         `uvx abracadapi update` loses the changes. Put your code in another folder.\n\
         - {find} Look there before you write a call: do not guess names.\n\
         - `README.md` has the first call, the errors, the pages and the options.\n\
         - The client already waits, tries again and goes through the pages. Do not write that again.\n\
         - The credential comes from `{variable}`. Never write it in the code.\n\
         - After a change of the API, check the code that uses this SDK: {check}.\n"
    )
}

/// The words that name an API: those asked for, or its title without "API".
pub fn title<'a>(title: &'a str, asked: Option<&'a str>) -> &'a str {
    let lower = title.to_ascii_lowercase();
    let end = lower.trim_end_matches(" api").trim_end_matches(" rest").len();
    let name = asked.unwrap_or(title.get(..end).unwrap_or(title));
    // A title in another alphabet leaves nothing for a name.
    if name.contains(|c: char| c.is_ascii_alphabetic()) { name } else { "my_api" }
}
