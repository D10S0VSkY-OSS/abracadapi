//! Names in the ways that languages write them, from whatever the document uses.

/// `createdAt`, `created-at` and `Created At` give `created_at`.
pub fn snake(text: &str) -> String {
    let words = words(text);
    let name = words.join("_").to_lowercase();
    start_with_letter(name, "n_")
}

/// `issue-comment` gives `IssueComment`.
pub fn pascal(text: &str) -> String {
    let name: String = words(text).into_iter().map(capital).collect();
    start_with_letter(name, "N")
}

/// `issue-comment` gives `issueComment`.
pub fn camel(text: &str) -> String {
    let mut words = words(text).into_iter();
    let first = words.next().unwrap_or_default().to_lowercase();
    let rest = words.map(capital).collect::<String>();
    start_with_letter(first + &rest, "n")
}

fn capital(word: String) -> String {
    let mut chars = word.chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    first + chars.as_str()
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

/// Letters that languages take in a name: English ones and those with accents.
pub fn is_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, 'À'..='Ö' | 'Ø'..='ö' | 'ø'..='ÿ')
}

fn is_word_part(c: char) -> bool {
    is_letter(c) || c.is_ascii_digit()
}
