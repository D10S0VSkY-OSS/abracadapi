//! Names that Go accepts, in the way that Go people write them.

mod taken;

use std::collections::HashSet;

use abracadapi_plan::{is_letter, snake};
use abracadapi_spec::without_accents;
use taken::{FILE_ENDS, INITIALISMS, LANGUAGE, OF_METHODS, STANDARD};

fn has(list: &str, name: &str) -> bool {
    list.split_whitespace().any(|one| one == name)
}

/// `user_id` gives `UserID`.
pub fn exported(text: &str) -> String {
    words(text).iter().map(|word| capital(word)).collect()
}

/// `user_id` gives `userID`, and `type` gives `typeValue`.
fn local(text: &str) -> String {
    let words = words(text);
    let Some((first, rest)) = words.split_first() else { return "value".to_owned() };
    let rest: String = rest.iter().map(|word| capital(word)).collect();
    format!("{}{rest}", first.to_lowercase())
}

fn words(text: &str) -> Vec<String> {
    if !text.contains(|c: char| is_letter(c) || c.is_ascii_digit()) {
        // An alphabet without capitals needs a letter in front to be exported.
        let kept: String = text.chars().filter(|c| is_other_letter(*c)).collect();
        return if kept.is_empty() { vec!["n".to_owned()] } else { vec![format!("x{kept}")] };
    }
    snake(text).split('_').filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

/// Chinese, Japanese, Korean, Greek and Cyrillic.
fn is_other_letter(c: char) -> bool {
    matches!(c, 'α'..='ω' | 'А'..='я' | 'ぁ'..='ゖ' | 'ァ'..='ヺ' | '一'..='鿋' | '가'..='힣')
}

fn capital(word: &str) -> String {
    let one = word.strip_suffix('s').filter(|one| has(INITIALISMS, one));
    match one {
        _ if has(INITIALISMS, word) => word.to_uppercase(),
        Some(one) => format!("{}s", one.to_uppercase()),
        None => {
            let mut chars = word.chars();
            let first = chars.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            first + chars.as_str()
        }
    }
}

/// The end of the name of a constant: `KindToy`, `Size10`.
pub fn of_value(text: &str) -> String {
    let name = exported(text);
    let has_digit = text.starts_with(|c: char| c.is_ascii_digit());
    match name.strip_prefix('N').filter(|_| has_digit) {
        Some(number) => number.to_owned(),
        None if text.is_empty() => "Empty".to_owned(),
        None if name == "N" && text != "n" && text != "N" => "Value".to_owned(),
        None => name,
    }
}

/// The path of the module: `github.com/shop/shop-go` as it is, or one word.
pub fn module(text: &str) -> String {
    if !text.contains('/') {
        return snake(&without_accents(text));
    }
    let valid = |c: &char| c.is_ascii_alphanumeric() || "-._~".contains(*c);
    let parts = text.split('/').map(|part| part.chars().filter(valid).collect::<String>());
    let parts = parts.map(|part| part.trim_matches('.').to_owned()).filter(|part| !part.is_empty());
    let parts: Vec<String> = parts.collect();
    match parts.split_first() {
        Some((host, rest)) => [&[host.to_lowercase()], rest].concat().join("/"),
        None => "my_api".to_owned(),
    }
}

/// The word before the version in the path of a module, in `snake_case`.
pub fn last_word(module: &str) -> String {
    let is_version = |part: &&str| {
        part.strip_prefix('v')
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    };
    let last = module.rsplit('/').find(|part| !is_version(part)).unwrap_or(module);
    snake(last)
}

/// `pet_store` gives `petstore`, and `time` gives `timeapi`: Go has its own.
pub fn package(word: &str) -> String {
    let name: String = word.chars().filter(char::is_ascii_alphanumeric).collect();
    let is_taken = has(STANDARD, &name) || has(LANGUAGE, &name);
    if is_taken { format!("{name}api") } else { name }
}

/// Gives each name once.
#[derive(Default)]
pub struct Scope {
    taken: HashSet<String>,
}

impl Scope {
    pub fn new(taken: &[&str]) -> Self {
        Self { taken: taken.iter().map(|name| (*name).to_owned()).collect() }
    }

    /// The name, or the name with a number.
    pub fn unique(&mut self, name: &str) -> String {
        let mark = if name.ends_with(|c: char| c.is_ascii_digit()) { "_" } else { "" };
        let mut free = name.to_owned();
        let mut count = 2;
        while !self.taken.insert(free.clone()) {
            free = format!("{name}{mark}{count}");
            count += 1;
        }
        free
    }

    /// The name of an argument.
    pub fn argument(&mut self, text: &str) -> String {
        let name = local(text);
        let is_taken = has(LANGUAGE, &name) || has(OF_METHODS, &name);
        self.unique(&if is_taken { format!("{name}Value") } else { name })
    }

    /// The name of a file, without `.go`.
    pub fn file(&mut self, name: &str) -> String {
        // One letter is the end of our own `types_a.go`.
        let is_special =
            name.rsplit_once('_').is_some_and(|(_, end)| end.len() == 1 || has(FILE_ENDS, end));
        self.unique(&if is_special { format!("{name}_api") } else { name.to_owned() })
    }
}
