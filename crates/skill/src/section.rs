//! One operation in a reference file.

use abracadapi_spec::{
    Body, BodyKind, Document, Location, Operation, Parameter, Style, Type, digest, outline, summary,
};

use crate::markdown::code;

/// `- issues: `GET /issues` List issues (issues/list)`
pub fn line(area: &str, operation: &Operation) -> String {
    let title = title(operation);
    format!("- {area} | {} | {title}\n", code(&format!("{} {}", operation.method, operation.path)))
}

fn title(operation: &Operation) -> String {
    let own = summary(&operation.summary, 120);
    if own.is_empty() { summary(&operation.description, 120) } else { own }
}

pub fn write(doc: &Document, operation: &Operation) -> String {
    let call = code(&format!("{} {}", operation.method, operation.path));
    let mut out = format!("\n## {call}\n\n");
    let title = title(operation);
    let description = digest(&operation.description, 600);
    for text in [&title, &description] {
        if !text.is_empty()
            && !(text == &description && description == title && out.contains(&title))
        {
            out.push_str(&format!("{text}\n\n"));
        }
    }
    if operation.deprecated {
        out.push_str("Deprecated.\n\n");
    }
    if operation.public {
        out.push_str("Needs no credential.\n\n");
    }
    operation.parameters.iter().for_each(|one| out.push_str(&parameter(doc, one)));
    if let Some(body) = &operation.body {
        out.push_str(&write_body(doc, body));
    }
    let returns = outline::of_reply(doc, operation, 1);
    out.push_str(&format!("- returns: {}\n", code(&returns)));
    out
}

fn parameter(doc: &Document, parameter: &Parameter) -> String {
    let place = match parameter.location {
        Location::Path => "path",
        Location::Query => "query",
        Location::Header => "header",
        Location::Cookie => "cookie",
    };
    let ty = Type::read(doc, &parameter.schema);
    let how = match (parameter.style, &ty) {
        (Style::Repeat, Type::List(_)) => ", repeat it for each value",
        (Style::Comma, Type::List(_)) => ", values separated by commas",
        (Style::Space, _) => ", values separated by spaces",
        (Style::Pipe, _) => ", values separated by |",
        (Style::Deep, Type::List(_)) => ", written as name[]=value for each one",
        (Style::Deep, _) => ", written as name[key]=value",
        (Style::Json, _) => ", written as JSON",
        _ => "",
    };
    let required = if parameter.required { ", required" } else { "" };
    let default = parameter.schema.get("default").filter(|value| !value.is_null());
    let default = default.map(|value| format!(", default {}", code(&value.to_string())));
    let default = default.unwrap_or_default();
    let about = digest(&parameter.description, 240);
    let about = if about.is_empty() { about } else { format!(": {about}") };
    let ty = code(&outline::of_type(doc, &ty, 1));
    format!("- {} ({place}{required}{how}) {ty}{default}{about}\n", code(&parameter.name))
}

fn write_body(doc: &Document, body: &Body) -> String {
    let kind = match body.kind {
        BodyKind::Json => "JSON",
        BodyKind::Form => "form, nested values as name[key]=value and lists as name[]=value",
        BodyKind::Multipart => "multipart",
        BodyKind::Raw => "the file as it is",
    };
    let required = if body.required { ", required" } else { "" };
    let shape = code(&outline::of_type(doc, &Type::read(doc, &body.schema), 2));
    format!("- body ({kind}{required}, {}) {shape}\n", code(&body.content_type))
}
