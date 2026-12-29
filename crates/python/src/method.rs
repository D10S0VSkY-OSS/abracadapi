//! A method of the plan with Python names and types.

use std::collections::BTreeSet;

use abracadapi_plan::{Method as Plan, Named, Place, Reply as Planned, pascal};
use abracadapi_spec::{Operation, Style, Type, summary};

use crate::{
    classes::Classes,
    names,
    text::{docstring, string, wrap},
};

pub struct Method<'a> {
    pub name: String,
    pub operation: &'a Operation,
    pub arguments: Vec<Argument>,
    pub reply: Reply,
    /// Whether the fields of the body are arguments of their own.
    pub body_is_open: bool,
    /// The header that makes it safe to repeat.
    pub key: Option<String>,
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
    pub is_in_path: bool,
}

/// The same as in the plan, with the types written.
#[derive(PartialEq, Eq)]
pub enum Reply {
    Nothing,
    Text,
    Bytes,
    Json(String),
    Events(String),
    Linked(String),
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
    pub fn new(name: String, named: Named<'a>, group: &str, sources: &mut Sources) -> Self {
        let hint = format!("{}{}", pascal(group), pascal(&name));
        let mut plan = Plan::new(sources.params.doc(), named);
        let key = plan.take_key();
        let mut scope = names::of_method();
        let argument = |one: abracadapi_plan::Argument| Argument {
            ty: sources.input(&one.ty, &format!("{hint}{}", pascal(&one.name))),
            name: scope.unique(&one.name),
            is_in_path: one.is_in_path(),
            wire: one.wire,
            required: one.required,
            about: one.about,
            place: one.place,
        };
        let arguments = plan.arguments.into_iter().map(argument).collect();
        let hint = &format!("{hint}Reply");
        let reply = match plan.reply {
            Planned::Nothing => Reply::Nothing,
            Planned::Text => Reply::Text,
            Planned::Bytes => Reply::Bytes,
            Planned::Json(ty) => Reply::Json(sources.output(&ty, hint)),
            Planned::Events(ty) => Reply::Events(sources.output(&ty, hint)),
            Planned::Linked(item) => Reply::Linked(sources.output(&item, hint)),
            Planned::Cursor { page, item, parameter } => {
                let page = sources.output(&page, hint);
                Reply::Cursor(page, sources.output(&item, &format!("{hint}Item")), parameter)
            }
        };
        let (operation, body_is_open) = (plan.operation, plan.body_is_open);
        Self { name, operation, arguments, reply, body_is_open, key }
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
    pub fn declaration(&self) -> String {
        match self.required {
            true => format!("{}: {}", self.name, self.ty),
            false => format!("{}: {} | Omit = OMIT", self.name, self.ty),
        }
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
