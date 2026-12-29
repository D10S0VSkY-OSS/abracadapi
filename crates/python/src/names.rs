//! Names that Python accepts and that generated code does not use for something else.

mod taken;

use abracadapi_plan::{Scope, snake};
use taken::{BUILT_IN, MODULES, OF_MODELS, RESERVED};

/// `Platform` gives `platform_api`, because Python has its own `platform`.
pub fn package(text: &str) -> String {
    let name = snake(text);
    let is_taken = MODULES.split_whitespace().any(|module| module == name);
    if is_taken { format!("{name}_api") } else { plain().unique(&name) }
}

/// A scope without the words of the language.
pub fn plain() -> Scope {
    Scope::new(&[&RESERVED])
}

/// The groups of a client, which has methods of its own.
pub fn of_client() -> Scope {
    Scope::new(&[&RESERVED, &["send", "close"]])
}

/// The methods of a group. `list` may keep its name: it is what people expect.
pub fn of_group() -> Scope {
    plain().free("list")
}

/// The arguments of a method, whose body imports `models`.
pub fn of_method() -> Scope {
    Scope::new(&[&RESERVED, &["models"]])
}

/// The classes of a file.
pub fn of_classes() -> Scope {
    Scope::new(&[&RESERVED, &BUILT_IN])
}

/// The fields of a model.
pub fn of_model() -> Scope {
    Scope::new(&[&RESERVED, &OF_MODELS])
}

/// Whether the text can be a Python name as it is.
pub fn is_name(text: &str) -> bool {
    let valid = text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid && !text.is_empty() && !text.starts_with(|c: char| c.is_ascii_digit()) && !is_word(text)
}

fn is_word(text: &str) -> bool {
    RESERVED.iter().take_while(|word| **word != "self").any(|word| *word == text)
}
