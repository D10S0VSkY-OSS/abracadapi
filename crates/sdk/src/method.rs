//! One operation as a Python method.

use std::collections::BTreeSet;

use api2sdk_spec::{Body, BodyKind, Location, Operation, ReplyKind, Style, Type, summary};

use crate::{
    classes::Classes,
    names::{Scope, pascal, snake},
    naming::Named,
    text::{docstring, string, wrap},
};

pub struct Method<'a> {
    pub name: String,
    pub operation: &'a Operation,
    pub arguments: Vec<Argument>,
    pub reply: Reply,
    /// Whether the fields of the body are arguments of their own.
    pub body_is_open: bool,
}

pub struct Argument {
    /// In Python.
    pub name: String,
    /// In the request.
    pub wire: String,
    pub ty: String,
    pub required: bool,
    pub about: String,
    pub place: Place,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    In(Location, Style),
    Body,
}

#[derive(PartialEq, Eq)]
pub enum Reply {
    Nothing,
    Text,
    Bytes,
    Json(String),
    Events(String),
    /// The type of the items; the next page is in the `Link` header.
    Linked(String),
    /// The type of the page, of its items, and the parameter for the next one.
    Cursor(String, String, &'static str),
}

/// Where the classes of a method come from and what its file imports.
pub struct Sources<'a, 'b> {
    pub models: &'b mut Classes<'a>,
    pub params: &'b mut Classes<'a>,
    pub imports: &'b mut BTreeSet<&'static str>,
}

impl Sources<'_, '_> {
    fn input(&mut self, ty: &Type, hint: &str) -> String {
        let (written, used) = self.params.outside(ty, hint);
        self.imports.extend(used);
        written
    }

    fn output(&mut self, ty: &Type, hint: &str) -> String {
        let (written, used) = self.models.outside(ty, hint);
        self.imports.extend(used);
        written
    }
}

impl<'a> Method<'a> {
    pub fn new(named: Named<'a>, group: &str, sources: &mut Sources) -> Self {
        let Named { method: name, operation } = named;
        let hint = format!("{}{}", pascal(group), pascal(&name));
        let mut scope = Scope::with(&["models"]);
        let mut arguments = Vec::new();
        for parameter in &operation.parameters {
            let ty = sources.params.read(&parameter.schema);
            arguments.push(Argument {
                name: scope.unique(&snake(&parameter.name)),
                wire: parameter.name.clone(),
                ty: sources.input(&ty, &format!("{hint}{}", pascal(&parameter.name))),
                required: parameter.required,
                about: summary(&parameter.description, 200),
                place: Place::In(parameter.location, parameter.style),
            });
        }
        let body = operation.body.as_ref();
        let (fields, body_is_open) =
            body.map(|body| body_arguments(body, &hint, &mut scope, sources)).unwrap_or_default();
        arguments.extend(fields);
        // Required first: Python wants it so for the ones given by position.
        arguments.sort_by_key(|argument| (!argument.is_positional(), !argument.required));
        let reply = reply(operation, &hint, sources);
        Self { name, operation, arguments, reply, body_is_open }
    }

    pub fn docstring(&self) -> String {
        let operation = self.operation;
        let call = format!("{} {}", operation.method, operation.path);
        let title = if operation.summary.is_empty() { &call } else { &operation.summary };
        let mut parts = vec![summary(title, 90)];
        parts.push(summary(&operation.description, 500));
        if operation.deprecated {
            parts.push("Deprecated.".to_owned());
        }
        parts.retain(|part| !part.is_empty());
        parts.dedup();
        let mut text = docstring(&parts, 8);
        let about = self.arguments.iter().filter(|argument| !argument.about.is_empty());
        let about: Vec<String> = about
            .map(|argument| {
                let line = format!("    {}: {}", argument.name, argument.about);
                let line = line.replace('\\', "\\\\").replace('"', "'");
                wrap(line.trim_start(), 84, "    ")
            })
            .map(|lines| format!("            {}", lines.replace('\n', "\n            ")))
            .collect();
        if !about.is_empty() {
            let body = text.trim_end().trim_end_matches("\"\"\"").trim_end().to_owned();
            text = format!("{body}\n\n        Args:\n{}\n        \"\"\"\n", about.join("\n"));
        }
        text
    }
}

impl Argument {
    pub fn is_positional(&self) -> bool {
        matches!(self.place, Place::In(Location::Path, _))
    }

    pub fn declaration(&self) -> String {
        match self.required {
            true => format!("{}: {}", self.name, self.ty),
            false => format!("{}: {} | Omit = OMIT", self.name, self.ty),
        }
    }
}

/// One argument per field when the body is an object; if not, `body`.
fn body_arguments(
    body: &Body,
    hint: &str,
    scope: &mut Scope,
    sources: &mut Sources,
) -> (Vec<Argument>, bool) {
    let ty = sources.params.read(&body.schema);
    let fields = sources.params.fields_of(&ty).filter(|_| body.kind != BodyKind::Raw);
    let Some(object) = fields else {
        let ty = if body.kind == BodyKind::Raw { Type::Any } else { ty };
        let whole = Argument {
            name: scope.unique("body"),
            wire: String::new(),
            ty: sources.input(&ty, &format!("{hint}Body")),
            required: body.required,
            about: String::new(),
            place: Place::Body,
        };
        return (vec![whole], false);
    };
    let mut argument = |field: api2sdk_spec::Field| Argument {
        name: scope.unique(&snake(&field.name)),
        ty: sources.input(&field.ty, &format!("{hint}{}", pascal(&field.name))),
        wire: field.name,
        required: field.required && body.required,
        about: summary(&field.description, 200),
        place: Place::Body,
    };
    (object.fields.into_iter().map(&mut argument).collect(), true)
}

fn reply(operation: &Operation, hint: &str, sources: &mut Sources) -> Reply {
    let hint = &format!("{hint}Reply");
    let ty = sources.models.read(&operation.reply.schema);
    match operation.reply.kind {
        ReplyKind::Empty => Reply::Nothing,
        ReplyKind::Text => Reply::Text,
        ReplyKind::Binary => Reply::Bytes,
        ReplyKind::Events => Reply::Events(sources.output(&ty, hint)),
        ReplyKind::Json => {
            let has = |names: &[&str]| {
                operation
                    .parameters
                    .iter()
                    .any(|parameter| names.contains(&parameter.name.as_str()))
            };
            let is_read = operation.method == "GET";
            if let (Type::List(item), true, true) = (&ty, is_read, has(&["page", "per_page"])) {
                return Reply::Linked(sources.output(item, hint));
            }
            let item = sources.models.fields_of(&ty).and_then(|object| cursor_item(&object.fields));
            if let (Some(item), true, true) = (item, is_read, has(&["starting_after"])) {
                let page = sources.output(&ty, hint);
                return Reply::Cursor(
                    page,
                    sources.output(&item, &format!("{hint}Item")),
                    "starting_after",
                );
            }
            Reply::Json(sources.output(&ty, hint))
        }
    }
}

/// The items of `{"data": [...], "has_more": true}`.
fn cursor_item(fields: &[api2sdk_spec::Field]) -> Option<Type> {
    let field = |name: &str| fields.iter().find(|field| field.name == name && field.required);
    match (&field("data")?.ty, &field("has_more")?.ty) {
        (Type::List(item), Type::Bool) => Some((**item).clone()),
        _ => None,
    }
}

/// The names that a text of Python writes as a list of strings.
pub fn style_name(style: Style) -> String {
    string(match style {
        Style::Repeat => "repeat",
        Style::Comma => "comma",
        Style::Space => "space",
        Style::Pipe => "pipe",
        Style::Deep => "deep",
        Style::Json => "json",
    })
}
