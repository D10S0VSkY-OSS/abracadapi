//! Python names from whatever the document uses.

use std::collections::HashSet;

/// Words of the language, and names that generated code uses for something else.
const RESERVED: [&str; 57] = [
    "False",
    "None",
    "True",
    "and",
    "as",
    "assert",
    "async",
    "await",
    "break",
    "class",
    "continue",
    "def",
    "del",
    "elif",
    "else",
    "except",
    "finally",
    "for",
    "from",
    "global",
    "if",
    "import",
    "in",
    "is",
    "lambda",
    "nonlocal",
    "not",
    "or",
    "pass",
    "raise",
    "return",
    "try",
    "while",
    "with",
    "yield",
    "self",
    "int",
    "str",
    "float",
    "bool",
    "list",
    "dict",
    "bytes",
    "type",
    "Any",
    "BaseModel",
    "Field",
    "Literal",
    "Model",
    "NotRequired",
    "Sequence",
    "Mapping",
    "TypedDict",
    "Upload",
    "Omit",
    "OMIT",
    "object",
];
/// Attributes that a Pydantic model already has.
const OF_MODELS: [&str; 29] = [
    "construct",
    "copy",
    "dict",
    "fields",
    "from_orm",
    "json",
    "model_computed_fields",
    "model_config",
    "model_construct",
    "model_copy",
    "model_dump",
    "model_dump_json",
    "model_extra",
    "model_fields",
    "model_fields_set",
    "model_json_schema",
    "model_parametrized_name",
    "model_post_init",
    "model_rebuild",
    "model_validate",
    "model_validate_json",
    "model_validate_strings",
    "parse_file",
    "parse_obj",
    "parse_raw",
    "schema",
    "schema_json",
    "update_forward_refs",
    "validate",
];

/// `createdAt`, `created-at` and `Created At` give `created_at`.
pub fn snake(text: &str) -> String {
    let words = words(text);
    let name = words.join("_").to_lowercase();
    start_with_letter(name, "n_")
}

/// `issue-comment` gives `IssueComment`.
pub fn pascal(text: &str) -> String {
    let capital = |word: String| {
        let mut chars = word.chars();
        let first = chars.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        first + chars.as_str()
    };
    let name: String = words(text).into_iter().map(capital).collect();
    start_with_letter(name, "N")
}

fn start_with_letter(name: String, prefix: &str) -> String {
    let good = name.chars().next().is_some_and(is_letter);
    if good { name } else { format!("{prefix}{name}") }
}

/// Splits on symbols and on capitals: `HTTPServer2Id` is `HTTP`, `Server2`, `Id`.
fn words(text: &str) -> Vec<String> {
    let text = match text.strip_prefix(['+', '-']) {
        // GitHub has a field called `+1` and another called `-1`.
        Some(rest) if text.starts_with('+') => format!("plus {rest}"),
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => format!("minus {rest}"),
        _ => text.to_owned(),
    };
    let chars: Vec<char> = text.chars().collect();
    let mut words = vec![String::new()];
    for (at, c) in chars.iter().enumerate() {
        let before = at.checked_sub(1).and_then(|at| chars.get(at));
        let after = chars.get(at + 1);
        let from_small = before.is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        let last_capital = before.is_some_and(char::is_ascii_uppercase)
            && after.is_some_and(char::is_ascii_lowercase);
        let starts = c.is_ascii_uppercase() && (from_small || last_capital);
        if starts || !is_word_part(*c) {
            words.push(String::new());
        }
        if let (true, Some(word)) = (is_word_part(*c), words.last_mut()) {
            word.push(*c);
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

/// Letters that Python takes in a name: English ones and those with accents.
fn is_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, 'À'..='Ö' | 'Ø'..='ö' | 'ø'..='ÿ')
}

fn is_word_part(c: char) -> bool {
    is_letter(c) || c.is_ascii_digit()
}

/// Whether the text can be a Python name as it is.
pub fn is_name(text: &str) -> bool {
    let valid = text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid && !text.is_empty() && !text.starts_with(|c: char| c.is_ascii_digit()) && !is_word(text)
}

fn is_word(text: &str) -> bool {
    RESERVED.iter().take_while(|word| **word != "self").any(|word| *word == text)
}

/// Gives each name once inside a scope.
#[derive(Debug, Default)]
pub struct Scope {
    used: HashSet<String>,
}

impl Scope {
    pub fn with(used: &[&str]) -> Self {
        Self { used: used.iter().map(|name| (*name).to_owned()).collect() }
    }

    /// The scope of the fields of a model.
    pub fn of_model() -> Self {
        Self::with(&OF_MODELS)
    }

    /// Like `unique`, and `list` may keep its name: it is what people expect.
    pub fn unique_method(&mut self, name: &str) -> String {
        if name == "list" && self.used.insert(name.to_owned()) {
            return name.to_owned();
        }
        self.unique(name)
    }

    pub fn unique(&mut self, name: &str) -> String {
        let is_taken = |name: &str| self.used.contains(name) || RESERVED.contains(&name);
        let mut free = name.to_owned();
        if is_taken(&free) {
            free.push('_');
        }
        let mut count = 2;
        while is_taken(&free) {
            free = format!("{name}_{count}");
            count += 1;
        }
        self.used.insert(free.clone());
        free
    }
}
