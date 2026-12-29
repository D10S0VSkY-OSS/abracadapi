//! Lines as `rustfmt` leaves them.

const WIDTH: usize = 100;
/// The longest arguments of a call in one line.
const CALL: usize = 60;
/// The longest value with fields in one line.
const LITERAL: usize = 18;

fn width(text: &str) -> usize {
    text.chars().count()
}

/// `before(arguments)after`, with one argument per line when they are long.
pub fn call(indent: usize, before: &str, arguments: &[String], after: &str) -> String {
    list(indent, before, arguments, after, CALL)
}

/// `outer(inner(argument))after`
pub fn nested(indent: usize, outer: &str, inner: &str, argument: &str, after: &str) -> String {
    let margin = " ".repeat(indent);
    let inside = format!("{inner}({argument})");
    if width(&inside) <= CALL {
        return format!("{margin}{outer}({inside}){after}\n");
    }
    format!("{margin}{outer}({inner}(\n{margin}    {argument},\n{margin})){after}\n")
}

/// A function up to its `{`.
pub fn signature(indent: usize, before: &str, arguments: &[String], after: &str) -> String {
    let line = list(indent, before, arguments, after, WIDTH);
    if line.lines().count() == 1 {
        return line;
    }
    let one = |argument: &String| match argument.split_once(": ") {
        Some((name, ty)) => typed(indent + 4, name, ty),
        None => argument.clone(),
    };
    list(indent, before, &arguments.iter().map(one).collect::<Vec<_>>(), after, 0)
}

fn list(indent: usize, before: &str, items: &[String], after: &str, limit: usize) -> String {
    let margin = " ".repeat(indent);
    let inside = items.join(", ");
    let line = format!("{margin}{before}({inside}){after}\n");
    if width(&inside) <= limit && width(&line) <= WIDTH + 1 {
        return line;
    }
    let items: String = items.iter().map(|item| format!("{margin}    {item},\n")).collect();
    format!("{margin}{before}(\n{items}{margin}){after}\n")
}

/// `Self { a, b }`
pub fn literal(indent: usize, fields: &[String]) -> String {
    let margin = " ".repeat(indent);
    let inside = fields.join(", ");
    if width(&inside) <= LITERAL {
        return format!("{margin}Self {{ {inside} }}\n");
    }
    let fields: String = fields.iter().map(|field| format!("{margin}    {field},\n")).collect();
    format!("{margin}Self {{\n{fields}{margin}}}\n")
}

/// `name: Type,` of a struct: a long type goes in the next line, or in several.
pub fn field(indent: usize, name: &str, ty: &str) -> String {
    let margin = " ".repeat(indent);
    let next = format!("{margin}    {ty},\n");
    if width(&format!("{margin}{name}: {ty},")) > WIDTH && width(&next) <= WIDTH + 1 {
        return format!("{margin}{name}:\n{next}");
    }
    format!("{margin}{},\n", typed(indent, name, ty))
}

/// `name: Type`, with what is inside the type in its own line when it is long.
fn typed(indent: usize, name: &str, ty: &str) -> String {
    let margin = " ".repeat(indent);
    let line = format!("{name}: {ty}");
    let inside = ty.strip_suffix('>').and_then(|ty| ty.split_once('<'));
    match inside {
        Some((outer, inner)) if indent + width(&line) + 1 > WIDTH => {
            let inner = match outer {
                "BTreeMap" => inner.replacen(", ", &format!(",\n{margin}    "), 1),
                _ => inner.to_owned(),
            };
            format!("{name}: {outer}<\n{margin}    {inner},\n{margin}>")
        }
        _ => line,
    }
}

/// `Name(Type),` of an `enum`.
pub fn variant(indent: usize, name: &str, ty: &str) -> String {
    list(indent, name, &[ty.to_owned()], ",", WIDTH)
}

/// `let name = format!("...");`
pub fn text(indent: usize, name: &str, text: &str) -> String {
    let margin = " ".repeat(indent);
    let value = format!("format!({text});");
    let line = format!("{margin}let {name} = {value}\n");
    let next = format!("{margin}    {value}\n");
    if width(&line) <= WIDTH + 1 {
        line
    } else if width(&next) <= WIDTH + 1 {
        format!("{margin}let {name} =\n{next}")
    } else {
        format!("{margin}let {name} = format!(\n{margin}    {text}\n{margin});\n")
    }
}

/// `use module::{A, b};`
pub fn import(module: &str, names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => format!("use {module}::{one};\n"),
        many => format!("use {module}::{{{}}};\n", many.join(", ")),
    }
}

/// `a_2` goes before `a_10`, and `a_b` before `ab`.
pub fn order(name: &str) -> Vec<(u8, u64, String)> {
    let mut parts: Vec<(u8, u64, String)> = Vec::new();
    for c in name.chars() {
        let kind = if c == '_' { 0 } else { 1 + u8::from(!c.is_ascii_digit()) };
        match parts.last_mut() {
            Some((last, _, text)) if *last == kind && kind > 0 => text.push(c),
            _ => parts.push((kind, 0, c.to_string())),
        }
    }
    for (_, number, text) in parts.iter_mut().filter(|(kind, _, _)| *kind == 1) {
        *number = text.parse().unwrap_or(u64::MAX);
    }
    parts
}
