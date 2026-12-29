//! Text of the document inside generated code. The document is not trusted: it
//! must not be able to close a string or a comment and go on as code.

use abracadapi_spec::is_hidden;
use serde_json::Value;
use unicode_ident::{is_xid_continue, is_xid_start};

/// The largest whole number that a `number` holds exactly.
const LARGEST: u64 = (1 << 53) - 1;

/// A string literal, with the quotes that need fewer escapes.
pub fn string(text: &str) -> String {
    let count = |quote| text.chars().filter(|c| *c == quote).count();
    let quote = if count('"') > count('\'') { '\'' } else { '"' };
    let mut out = String::from(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            c if c == quote => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            // `${` in plain quotes looks like a mistake.
            '{' if out.ends_with('$') => out.push_str("\\x7b"),
            c if is_hidden(c) => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// The type of one value: text, whole number or boolean.
pub fn literal(value: &Value) -> String {
    match value {
        Value::String(text) => string(text),
        Value::Number(number) if number.as_i64().is_none_or(|n| n.unsigned_abs() > LARGEST) => {
            "number".to_owned()
        }
        other => other.to_string(),
    }
}

/// The name of a field, with quotes only when it needs them.
pub fn key(name: &str) -> String {
    let mut chars = name.chars();
    let starts = chars.next().is_some_and(|c| is_xid_start(c) || matches!(c, '_' | '$'));
    let is_name = starts && chars.all(|c| is_xid_continue(c) || c == '$');
    if is_name { name.to_owned() } else { string(name) }
}

/// The fixed part of a path, inside a string or a template.
pub fn path(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        let is_plain = byte.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@%?#".contains(&byte);
        if is_plain {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A comment with these paragraphs, or nothing when all are empty.
pub fn comment(parts: &[String], tabs: usize) -> String {
    let margin = "\t".repeat(tabs);
    let width = 76 - 2 * tabs;
    let parts: Vec<String> =
        parts.iter().filter(|part| !part.is_empty()).map(|part| wrap(&safe(part), width)).collect();
    let text = parts.join("\n\n");
    if text.is_empty() {
        return String::new();
    }
    if !text.contains('\n') {
        return format!("{margin}/** {text} */\n");
    }
    let lines = text.lines().map(|line| format!("{margin} * {line}").trim_end().to_owned() + "\n");
    format!("{margin}/**\n{}{margin} */\n", lines.collect::<String>())
}

/// Without the end of the comment, and without orders to the tools that read it.
fn safe(text: &str) -> String {
    let mut text = text.replace("*/", "*\\/");
    for order in ["biome-ignore", "prettier-ignore", "eslint-disable"] {
        text = text.replace(order, &order.replace('-', " "));
    }
    let word = |word: &str| match word.strip_prefix('@') {
        Some(rest) => format!("\\@{rest}"),
        None => word.to_owned(),
    };
    text.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// A tag of a comment is written after its text was made safe.
pub fn tag(name: &str, comment: &str, tabs: usize) -> String {
    let margin = "\t".repeat(tabs);
    let end = format!("{margin} */\n");
    match comment.strip_suffix(&end) {
        Some(start) => format!("{start}{margin} * {name}\n{end}"),
        None => {
            let only = comment.trim().trim_start_matches("/** ").trim_end_matches(" */");
            format!("{margin}/**\n{margin} * {only}\n{margin} *\n{margin} * {name}\n{end}")
        }
    }
}

fn wrap(text: &str, width: usize) -> String {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let used = lines.last().map_or(0, |line| line.chars().count());
        if used > 0 && used + word.chars().count() >= width {
            lines.push(String::new());
        }
        if let Some(line) = lines.last_mut() {
            line.push_str(if line.is_empty() { "" } else { " " });
            line.push_str(word);
        }
    }
    lines.join("\n")
}
