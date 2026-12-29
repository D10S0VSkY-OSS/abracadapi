//! Lines as `rustfmt` leaves them.

const WIDTH: usize = 100;
/// The longest arguments of a call in one line.
const CALL: usize = 60;
/// The longest value with fields in one line.
const LITERAL: usize = 18;
/// The longest item of a list that shares its line with others.
const SHORT: usize = 10;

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
    let margin = " ".repeat(indent);
    let after = match after.strip_suffix(" {") {
        Some(reply) if indent + 1 + width(after) >= WIDTH => format!("{reply}\n{margin}{{"),
        _ => after.to_owned(),
    };
    list(indent, before, &arguments.iter().map(one).collect::<Vec<_>>(), &after, 0)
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

/// `&[a, b]` as an argument: when it is long, short items fill lines and others have
/// one each.
pub fn slice(indent: usize, items: &[String]) -> String {
    let inside = items.join(", ");
    if width(&inside) <= CALL {
        return format!("&[{inside}]");
    }
    let is_short = items.iter().all(|item| width(item) <= SHORT);
    let margin = " ".repeat(indent);
    let mut out = "&[".to_owned();
    let mut column = WIDTH;
    for item in items {
        let size = width(item) + 2;
        if is_short && column + size <= WIDTH {
            out.push(' ');
            column += size;
        } else {
            out.push_str(&format!("\n{margin}    "));
            column = indent + 3 + size;
        }
        out.push_str(&format!("{item},"));
    }
    format!("{out}\n{margin}]")
}

/// `#[name(value)]`
pub fn attribute(indent: usize, name: &str, value: &str) -> String {
    let margin = " ".repeat(indent);
    let line = format!("{margin}#[{name}({value})]\n");
    if width(&line) <= WIDTH + 1 {
        return line;
    }
    format!("{margin}#[{name}(\n{margin}    {value}\n{margin})]\n")
}

/// `Name { a, b }`
pub fn literal(indent: usize, name: &str, fields: &[String]) -> String {
    let margin = " ".repeat(indent);
    let inside = fields.join(", ");
    let line = format!("{margin}{name} {{ {inside} }}\n");
    if width(&inside) <= LITERAL && width(&line) <= WIDTH + 1 {
        return line;
    }
    let fields: String = fields.iter().map(|field| value(indent + 4, field)).collect();
    format!("{margin}{name} {{\n{fields}{margin}}}\n")
}

/// `name: value,` of a literal.
fn value(indent: usize, field: &str) -> String {
    let margin = " ".repeat(indent);
    let line = format!("{margin}{field},\n");
    let Some((name, value)) = field.split_once(": ").filter(|_| width(&line) > WIDTH + 1) else {
        return line;
    };
    // Only what has several steps is cut at one of them.
    let ends = [".into()", ".to_owned()"];
    let has_steps = value.starts_with("required.") || ends.iter().any(|end| value.ends_with(end));
    let steps = value.rsplit_once('.').filter(|_| has_steps);
    match steps {
        Some((start, end)) if indent + width(name) + width(start) + 2 >= WIDTH => {
            let next = format!("{margin}    {value},\n");
            if width(&next) <= WIDTH + 1 {
                return format!("{margin}{name}:\n{next}");
            }
            format!("{margin}{name}:\n{margin}    {start}\n{margin}        .{end},\n")
        }
        Some((start, end)) => format!("{margin}{name}: {start}\n{margin}    .{end},\n"),
        None => format!("{margin}{name}:\n{margin}    {value},\n"),
    }
}

/// `pub type Name = Type;`
pub fn alias(name: &str, ty: &str) -> String {
    let line = format!("pub type {name} = {ty};\n");
    if width(&line) <= WIDTH + 1 { line } else { format!("pub type {name} =\n    {ty};\n") }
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

/// `target = function(argument)`, in one line, two or four.
pub fn assign(indent: usize, target: &str, function: &str, argument: &str, after: &str) -> String {
    let margin = " ".repeat(indent);
    let value = format!("{function}({argument}){after}");
    let line = format!("{margin}{target} = {value}\n");
    let next = format!("{margin}    {value}\n");
    if width(&line) <= WIDTH + 1 {
        line
    } else if width(&next) <= WIDTH + 1 {
        format!("{margin}{target} =\n{next}")
    } else if indent + width(target) + width(function) + 4 < WIDTH {
        format!("{margin}{target} = {function}(\n{margin}    {argument},\n{margin}){after}\n")
    } else {
        let value = call(indent + 4, function, &[argument.to_owned()], after);
        format!("{margin}{target} =\n{value}")
    }
}

/// `pub use module::{one, two};`
pub fn export(module: &str, one: &str, two: &str) -> String {
    let line = format!("pub use {module}::{{{one}, {two}}};\n");
    let inside = format!("    {one}, {two},\n");
    if width(&line) <= WIDTH {
        line
    } else if width(&inside) <= WIDTH + 1 {
        format!("pub use {module}::{{\n{inside}}};\n")
    } else {
        format!("pub use {module}::{{\n    {one},\n    {two},\n}};\n")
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
