//! Text of the document inside generated code. The document is not trusted: it
//! must not be able to close a string or a comment and go on as code.

use abracadapi_spec::is_hidden;
use serde_json::Value;

/// A Python string literal.
pub fn string(text: &str) -> String {
    format!("\"{}\"", escape(text))
}

/// What goes between the quotes.
pub fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if is_hidden(c) => out.push_str(&format!("\\U{:08x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

/// A literal value: text, whole number or boolean.
pub fn literal(value: &Value) -> String {
    match value {
        Value::String(text) => string(text),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        other => other.to_string(),
    }
}

/// A docstring with these paragraphs, wrapped and indented.
pub fn docstring(parts: &[String], indent: usize) -> String {
    let margin = " ".repeat(indent);
    let lines: Vec<String> = parts.iter().map(|part| wrap(part, 96 - indent, "")).collect();
    let mut text = lines.join("\n\n").replace('\\', "\\\\");
    // Three quotes, or one next to the closing ones, would end the docstring.
    if text.contains("\"\"\"") || text.ends_with('"') {
        text = text.replace('"', "\\\"");
    }
    let text = text.replace('\n', &format!("\n{margin}"));
    let text = text.replace(&format!("\n{margin}\n"), "\n\n");
    let end = if text.contains('\n') { format!("\n{margin}") } else { String::new() };
    format!("{margin}\"\"\"{text}{end}\"\"\"\n")
}

/// Breaks a line at the width; the lines after the first start with `hang`.
pub fn wrap(text: &str, width: usize, hang: &str) -> String {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last().map_or(0, |line| line.chars().count());
        if line > 0 && line + word.chars().count() >= width {
            lines.push(hang.to_owned());
        } else if line > 0 {
            lines.iter_mut().last().into_iter().for_each(|line| line.push(' '));
        }
        lines.iter_mut().last().into_iter().for_each(|line| line.push_str(word));
    }
    lines.join("\n")
}
