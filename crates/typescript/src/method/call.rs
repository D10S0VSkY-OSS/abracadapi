//! What a method sends.

use abracadapi_plan::{Argument, Place as In, Reply};
use abracadapi_spec::{Body, BodyKind, Location, Style, Type};

use super::{Given, Method};
use crate::{
    layout::{Doc, property, render, text},
    text::{key, path, string},
};

impl Method<'_> {
    /// The parts of `runtime/values.ts` that the call uses.
    pub fn helpers(&self) -> Vec<&'static str> {
        let has_path = !self.path.is_empty();
        let has_style = self.params.iter().any(|one| style(&one.argument).is_some());
        let has_special = self.params.iter().any(is_special);
        [("segment", has_path), ("styled", has_style), ("record", has_special)]
            .into_iter()
            .filter_map(|(name, is_used)| is_used.then_some(name))
            .collect()
    }

    /// The body of the method.
    pub(super) fn call(&self, returns: Option<&str>) -> String {
        let send = match &self.reply {
            Reply::Nothing => "nothing(",
            Reply::Text => "text(",
            Reply::Bytes => "bytes(",
            Reply::Json(_) => "json(",
            Reply::Events(_) => "events(",
            Reply::Linked(_) => "linked(",
            Reply::Cursor { parameter, .. } => &format!("cursor(\"{parameter}\", "),
        };
        let mut out = format!(
            "\t\treturn this.#client.{send}options, {{\n\t\t\tmethod: {},\n\t\t\tpath: {},\n",
            string(&self.operation.method),
            self.path()
        );
        for (location, name) in [
            (Location::Query, "query"),
            (Location::Header, "headers"),
            (Location::Cookie, "cookies"),
        ] {
            let is_there =
                |one: &&Given| matches!(one.argument.place, In::In(at, _) if at == location);
            out.push_str(&values(name, self.params.iter().filter(is_there)));
        }
        if let Some(name) = &self.key {
            out.push_str(&property("key", string(name), 3));
        }
        if let Some(body) = &self.operation.body {
            out.push_str(&self.body(body));
        }
        if let Some(returns) = returns {
            out.push_str(&property("returns", string(returns), 3));
        }
        out + "\t\t});\n"
    }

    /// The path as a string, or as a template when it has values.
    fn path(&self) -> String {
        let mut pieces = path(&self.operation.path);
        for one in &self.path {
            let mark = path(&format!("{{{}}}", one.argument.wire));
            pieces = pieces.replace(&mark, &format!("\u{1}{}\u{2}", one.code));
        }
        if !pieces.contains('\u{1}') {
            return string(&pieces);
        }
        format!("`{}`", pieces.replace('\u{1}', "${segment(").replace('\u{2}', ")}"))
    }

    fn body(&self, body: &Body) -> String {
        let mut fields = self.params.iter().filter(|one| one.argument.place == In::Body);
        let mut out = if self.plan_is_open {
            values("body", fields)
        } else {
            fields
                .next()
                .map(|one| property("body", format!("params.{}", one.code), 3))
                .unwrap_or_default()
        };
        let kind = match body.kind {
            BodyKind::Json => "",
            BodyKind::Form => "\t\t\tkind: \"form\",\n",
            BodyKind::Multipart => "\t\t\tkind: \"multipart\",\n",
            BodyKind::Raw => "\t\t\tkind: \"raw\",\n",
        };
        out.push_str(kind);
        if let Some(name) = content_type(body) {
            out.push_str(&property("contentType", string(name), 3));
        }
        if self.plan_is_open && !body.required {
            out.push_str("\t\t\tbodyIsOptional: true,\n");
        }
        out
    }
}

/// What the runtime does not know already: `image/*` is not a type to send either.
fn content_type(body: &Body) -> Option<&str> {
    let name = body.content_type.as_str();
    let is_known = body.kind == BodyKind::Multipart
        || (body.kind == BodyKind::Json && name == "application/json");
    let is_good = name.chars().all(|c| c == ' ' || c.is_ascii_graphic()) && !name.contains('*');
    (!is_known && is_good).then_some(name)
}

/// `name: { ... }` with the values that go in one place.
fn values<'b>(name: &str, all: impl Iterator<Item = &'b Given>) -> String {
    let all: Vec<&Given> = all.collect();
    if all.is_empty() {
        return String::new();
    }
    if all.iter().any(|one| is_special(one)) {
        return record(name, &all);
    }
    let one = |one: &&Given| {
        let name = key(&one.argument.wire);
        let Some(style) = style(&one.argument) else {
            return property(&name, format!("params.{}", one.code), 4);
        };
        let start = text(format!("{name}: styled("));
        render(&[start, styled(one, style), text("),")], 4) + "\n"
    };
    format!("\t\t\t{name}: {{\n{}\t\t\t}},\n", all.iter().map(one).collect::<String>())
}

/// An object cannot have a field with these names without being taken for something else.
fn is_special(one: &Given) -> bool {
    matches!(one.argument.wire.as_str(), "then" | "__proto__")
}

/// The arguments of `styled`.
fn styled(one: &Given, style: &str) -> Doc {
    let value = text(format!("params.{},", one.code));
    let inside = vec![Doc::Soft, value, Doc::Line, text(string(style)), Doc::IfBroken(",")];
    Doc::Group(vec![Doc::Indent(inside), Doc::Soft])
}

/// The same values as a list of pairs.
fn record(name: &str, all: &[&Given]) -> String {
    let pair = |one: &&Given| {
        let value = vec![text(format!("params.{}", one.code))];
        let value = match style(&one.argument) {
            Some(style) => vec![text("styled("), styled(one, style), text(")")],
            None => value,
        };
        let start = vec![Doc::Soft, text(format!("{},", string(&one.argument.wire))), Doc::Line];
        let inside = [start, value, vec![Doc::IfBroken(",")]].concat();
        vec![Doc::Group(vec![text("["), Doc::Indent(inside), Doc::Soft, text("]")])]
    };
    let start = format!("{name}: record([");
    if let [one] = all {
        let parts =
            vec![Doc::Indent([vec![Doc::Soft], pair(one)].concat()), Doc::IfBroken(","), Doc::Soft];
        return render(&[text(start), Doc::Group(parts), text("]),")], 3) + "\n";
    }
    let lines: String =
        all.iter().map(|one| render(&[pair(one), vec![text(",")]].concat(), 4) + "\n").collect();
    format!("\t\t\t{start}\n{lines}\t\t\t]),\n")
}

/// How the value is written, when it is not the usual way or it is not a plain value.
fn style(argument: &Argument) -> Option<&'static str> {
    let In::In(_, style) = argument.place else { return None };
    let is_plain = matches!(
        argument.ty,
        Type::Bool
            | Type::Int
            | Type::Float
            | Type::Text
            | Type::DateTime
            | Type::Date
            | Type::Literal(_)
    );
    match style {
        Style::Repeat => None,
        Style::Json => Some("json"),
        _ if is_plain => None,
        Style::Comma => Some("comma"),
        Style::Space => Some("space"),
        Style::Pipe => Some("pipe"),
        Style::Deep => Some("deep"),
    }
}
