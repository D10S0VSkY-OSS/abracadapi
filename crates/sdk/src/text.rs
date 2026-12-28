//! Text of the document inside generated code. The document is not trusted: it
//! must not be able to close a string or a comment and go on as code.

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

/// Control characters, and those that change the order in which text is shown.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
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

/// Plain words from a description: no HTML, one line per paragraph.
fn paragraphs(text: &str) -> Vec<String> {
    let mut plain = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.replace("\r\n", "\n").replace("</p>", "\n\n").chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if in_tag || (is_hidden(c) && c != '\n') => {}
            c => plain.push(c),
        }
    }
    let joined = plain.split("\n\n").map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "));
    joined.filter(|paragraph| !paragraph.is_empty()).collect()
}

/// The first paragraph, up to `limit` characters.
pub fn summary(text: &str, limit: usize) -> String {
    let first = paragraphs(text).into_iter().next().unwrap_or_default();
    if first.chars().count() <= limit {
        return first;
    }
    let cut: String = first.chars().take(limit).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(start, _)| start);
    format!("{cut}…")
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
