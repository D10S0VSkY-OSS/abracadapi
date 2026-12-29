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

/// The words that name an API: those asked for, or its title without "API".
pub fn title<'a>(title: &'a str, asked: Option<&'a str>) -> &'a str {
    let lower = title.to_ascii_lowercase();
    let end = lower.trim_end_matches(" api").trim_end_matches(" rest").len();
    let name = asked.unwrap_or(title.get(..end).unwrap_or(title));
    // A title in another alphabet leaves nothing for a name.
    if name.contains(|c: char| c.is_ascii_alphabetic()) { name } else { "my_api" }
}
