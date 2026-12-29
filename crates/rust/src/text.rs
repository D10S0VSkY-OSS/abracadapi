//! Text of the document inside generated code. The document is not trusted: it
//! must not be able to close a string and go on as code.

use abracadapi_spec::is_hidden;

/// A Rust string literal.
pub fn string(text: &str) -> String {
    format!("\"{}\"", escape(text))
}

/// What goes between the quotes.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if is_hidden(c) => out.push_str(&format!("\\u{{{:x}}}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

/// The fixed part of a path, with what an address cannot carry as `%XX`.
pub fn fixed_path(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        let is_odd = !byte.is_ascii_graphic() || b"\"\\<>{}|^`".contains(&byte);
        if is_odd {
            out.push_str(&format!("%{byte:02X}"));
        } else {
            out.push(char::from(byte));
        }
    }
    out
}
