//! A type of the language and how it is written.

use crate::layout::{Doc, fit, is_short, render, text};

/// Every text, without losing the values that an editor suggests.
pub const ANY_TEXT: &str = "(string & {})";
pub const ANY_NUMBER: &str = "(number & {})";

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// `string`, `null`
    Word(&'static str),
    /// `"toy"`, `1`
    Value(String),
    /// Another type by its name.
    Named(String),
    /// `Dict<string>`
    Of(&'static str, Box<Shape>),
    List(Box<Shape>),
    Union(Vec<Shape>),
}

use Shape::{List, Named, Of, Union, Value, Word};

impl Shape {
    /// The parts of a union, once each.
    pub fn union(parts: Vec<Shape>) -> Self {
        let has_values = parts.iter().any(|part| matches!(part, Value(text) if is_text(text)));
        let mut kept: Vec<Shape> = Vec::new();
        for part in parts {
            let part = if has_values && part == Word("string") { Word(ANY_TEXT) } else { part };
            if !kept.contains(&part) {
                kept.push(part);
            }
        }
        kept.sort_by_key(|part| *part == Word("null"));
        if kept.len() == 1 { kept.remove(0) } else { Union(kept) }
    }

    /// Whether it is too long to be read as one of the parts of a union.
    pub fn needs_name(&self) -> bool {
        let is_nested = matches!(self, List(_) | Of(..));
        is_nested && !is_short(&self.doc())
    }

    pub fn doc(&self) -> Vec<Doc> {
        match self {
            Word(word) => vec![text(*word)],
            Value(name) | Named(name) => vec![text(name)],
            List(item) if item.is_named_or_null() => {
                [vec![text("(")], item.doc(), vec![text(")[]")]].concat()
            }
            List(item) => match &**item {
                Union(parts) => {
                    let inside = [vec![Doc::Soft], options(parts)].concat();
                    let all = vec![text("("), Doc::Indent(inside), Doc::Soft, text(")[]")];
                    vec![Doc::Group(all)]
                }
                item => [item.doc(), vec![text("[]")]].concat(),
            },
            Of(name, item) => generic(name, item),
            Union(parts) if self.is_named_or_null() => {
                let mut parts = parts.iter().map(Shape::doc);
                let first = parts.next().unwrap_or_default();
                [first, vec![text(" | null")]].concat()
            }
            Union(parts) => vec![Doc::Group(options(parts))],
        }
    }

    /// The type for `runtime/check.ts`, in one line. As the type, it takes values that the
    /// document does not list.
    pub fn plain(&self) -> String {
        match self {
            Word(ANY_TEXT) => "string".to_owned(),
            Word(ANY_NUMBER) => "number".to_owned(),
            Word(word) => (*word).to_owned(),
            Value(value) if is_text(value) => "string".to_owned(),
            Value(value) if matches!(value.as_str(), "true" | "false") => "boolean".to_owned(),
            Value(_) => "number".to_owned(),
            Named(name) => name.strip_prefix("models.").unwrap_or(name).to_owned(),
            Of(name, item) => format!("{name}<{}>", item.plain()),
            List(item) if matches!(**item, Union(_)) => format!("({})[]", item.plain()),
            List(item) => format!("{}[]", item.plain()),
            Union(parts) => {
                let mut kept: Vec<String> = Vec::new();
                for part in parts.iter().map(Shape::plain) {
                    if !kept.contains(&part) {
                        kept.push(part);
                    }
                }
                kept.join(" | ")
            }
        }
    }

    /// What goes after `name:`, with its space.
    pub fn after_colon(&self) -> Vec<Doc> {
        match self {
            Union(parts) if !self.is_named_or_null() => {
                let inside = [vec![Doc::Line], options(parts)].concat();
                vec![Doc::Group(vec![Doc::Indent(inside)])]
            }
            _ => [vec![text(" ")], self.doc()].concat(),
        }
    }

    /// `export type Name = ...;`
    pub fn declare(&self, name: &str) -> String {
        let start = format!("export type {name} =");
        let end = vec![text(";")];
        if !self.breaks_inside() {
            let value = Doc::Indent([vec![Doc::Line], self.doc()].concat());
            return render(&[text(start), Doc::Group(vec![value]), text(";")], 0);
        }
        let line = render(&[vec![text(format!("{start} "))], self.doc(), end.clone()].concat(), 0);
        // The value goes to the next line only when not even its start fits.
        let is_good = line.lines().next().is_some_and(|line| fit(&[text(line)], 0));
        if is_good { line } else { format!("{start}\n{}", render(&[self.doc(), end].concat(), 1)) }
    }

    fn breaks_inside(&self) -> bool {
        match self {
            List(item) if item.is_named_or_null() => false,
            List(item) => matches!(**item, Union(_)) || item.breaks_inside(),
            Of(_, item) => !item.is_short(),
            _ => false,
        }
    }

    /// `Item | null` stays in one line, whatever its length.
    fn is_named_or_null(&self) -> bool {
        matches!(self, Union(parts)
            if matches!(parts.as_slice(), [Named(_) | Of(..), Word("null")]))
    }

    fn is_short(&self) -> bool {
        matches!(self, Named(_) | Word(_)) || self.is_named_or_null()
    }
}

/// `Promise<...>`
pub fn generic(name: &str, item: &Shape) -> Vec<Doc> {
    if item.is_short() {
        return [vec![text(format!("{name}<"))], item.doc(), vec![text(">")]].concat();
    }
    let inside = [vec![Doc::Soft], item.doc()].concat();
    vec![Doc::Group(vec![text(format!("{name}<")), Doc::Indent(inside), Doc::Soft, text(">")])]
}

fn options(parts: &[Shape]) -> Vec<Doc> {
    let mut all = vec![Doc::IfBroken("| ")];
    for (at, part) in parts.iter().enumerate() {
        if at > 0 {
            all.extend([Doc::Line, text("| ")]);
        }
        all.extend(part.doc());
    }
    all
}

fn is_text(value: &str) -> bool {
    value.starts_with(['"', '\''])
}
