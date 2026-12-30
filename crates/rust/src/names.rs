//! Names that Rust accepts and that generated code does not use for something else.

use std::collections::HashSet;

use abracadapi_plan::{Scope, pascal, snake};
use abracadapi_spec::without_accents;

/// The longest name of a type. Those made from many nested fields are cut.
const LONGEST: usize = 60;

const KEYWORDS: [&str; 52] = [
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];
/// Types that generated code writes.
const TYPES: [&str; 24] = [
    "BTreeMap",
    "Box",
    "D",
    "Default",
    "Deserialize",
    "Deserializer",
    "Err",
    "Error",
    "File",
    "Form",
    "Into",
    "Map",
    "None",
    "Ok",
    "Option",
    "Result",
    "Self",
    "Serialize",
    "Some",
    "String",
    "Value",
    "Vec",
    "Events",
    "Page",
];
/// Crates in use, and names that Cargo refuses.
const CRATES: [&str; 14] = [
    "alloc",
    "bytes",
    "core",
    "futures",
    "http",
    "hyper",
    "proc_macro",
    "reqwest",
    "rustls",
    "serde",
    "serde_json",
    "std",
    "test",
    "tokio",
];

pub fn package(text: &str) -> String {
    let name = snake(&without_accents(text));
    let is_taken = CRATES.contains(&name.as_str()) || KEYWORDS.contains(&name.as_str());
    if is_taken { format!("{name}_api") } else { name }
}

/// The groups of a client, which has functions of its own and a file for each. Windows
/// has no files with some of these names.
pub fn of_client() -> Scope {
    let own = ["browser_login", "builder", "http", "new", "resources"];
    let of_traits = ["as_mut", "as_ref", "borrow", "clone", "deref", "drop", "into_iter"];
    Scope::new(&[&KEYWORDS, &own, &of_traits, &["aux", "con", "nul", "prn"]])
}

/// The options of a client. The plan has its own names for the rest.
pub fn of_builder() -> Scope {
    let operators = ["add", "bitand", "bitor", "bitxor", "div", "mul", "rem", "shl", "shr", "sub"];
    Scope::new(&[&KEYWORDS, &["build", "header", "http_client", "token_from"], &operators])
}

pub fn of_group() -> Scope {
    Scope::new(&[&KEYWORDS, &["clone", "new"]])
}

/// The arguments of a method, whose body has values and functions of its own.
pub fn of_method() -> Scope {
    Scope::new(&[&KEYWORDS, &["call", "form", "params", "path", "segment"]])
}

/// The fields of a struct. `extra` has those that the document does not list.
pub fn of_struct() -> Scope {
    Scope::new(&[&KEYWORDS, &["extra", "required"]])
}

/// `HTTPServer` gives `HttpServer`.
pub fn class(text: &str) -> String {
    pascal(&snake(text))
}

/// The type of the client, which others go next to.
pub fn client(package: &str) -> String {
    let own = ["ApiError", "BoxError", "Duration", "Events", "Http", "Page", "Place", "Settings"];
    let name: String = class(package).chars().take(LONGEST).collect();
    let is_taken = own.contains(&name.as_str()) || TYPES.contains(&name.as_str());
    if is_taken { format!("{name}Api") } else { name }
}

/// Gives each type or variant its name once.
pub struct Classes {
    taken: HashSet<String>,
}

impl Classes {
    pub fn of_types() -> Self {
        Self { taken: TYPES.map(str::to_owned).into() }
    }

    pub fn of_variants() -> Self {
        Self { taken: ["Self", UNLISTED].map(str::to_owned).into() }
    }

    /// The name, or the name with a number: types have no `_`.
    pub fn unique(&mut self, name: &str) -> String {
        let name: String = name.chars().take(LONGEST).collect();
        let mut free = name.clone();
        let mut count = 2;
        while !self.taken.insert(free.clone()) {
            free = format!("{name}{count}");
            count += 1;
        }
        free
    }
}

/// The variant with what the document does not list.
pub const UNLISTED: &str = "Unlisted";
