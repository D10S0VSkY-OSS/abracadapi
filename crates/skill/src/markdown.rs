//! Text of the document inside Markdown and shell examples. It is not trusted.

use abracadapi_spec::is_hidden;

/// Code between backticks: one line that cannot close them.
pub fn code(text: &str) -> String {
    let clean = |c: char| match c {
        '`' => '\'',
        '\n' | '\r' | '\t' => ' ',
        c => c,
    };
    let text: String = text.chars().map(clean).filter(|c| !is_hidden(*c)).collect();
    format!("`{text}`")
}

/// Whether an address can be pasted in a shell: nothing there means anything to it.
pub fn is_plain_url(url: &str) -> bool {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-._~:/%".contains(c);
    (url.starts_with("https://") || url.starts_with("http://")) && url.chars().all(is_plain)
}

/// The same for the name of a header, a cookie or a query parameter.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}
