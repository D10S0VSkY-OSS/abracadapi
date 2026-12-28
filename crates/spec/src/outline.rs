//! Types in one line: `{id: string, email?: string | null}`.

use crate::{Document, Operation, ReplyKind, Type};

/// Fields shown of each object.
const FIELDS: usize = 60;

/// What a call returns, with `depth` levels of its objects.
pub fn of_reply(doc: &Document, operation: &Operation, depth: usize) -> String {
    let reply = &operation.reply;
    match reply.kind {
        ReplyKind::Empty => "nothing".to_owned(),
        ReplyKind::Binary => "a file".to_owned(),
        ReplyKind::Text => "text".to_owned(),
        ReplyKind::Json | ReplyKind::Events => of_type(doc, &Type::read(doc, &reply.schema), depth),
    }
}

/// Opens named definitions `depth` levels down; below that, only the name.
pub fn of_type(doc: &Document, ty: &Type, depth: usize) -> String {
    match ty {
        Type::Any => "any".to_owned(),
        Type::Null => "null".to_owned(),
        Type::Bool => "boolean".to_owned(),
        Type::Int => "integer".to_owned(),
        Type::Float => "number".to_owned(),
        Type::Text => "string".to_owned(),
        Type::DateTime => "date-time".to_owned(),
        Type::Date => "date".to_owned(),
        Type::Bytes => "file".to_owned(),
        Type::Literal(values) => {
            values.iter().take(20).map(ToString::to_string).collect::<Vec<_>>().join(" | ")
        }
        Type::List(item) => format!("[{}]", of_type(doc, item, depth)),
        Type::Map(item) => format!("{{[key]: {}}}", of_type(doc, item, depth.saturating_sub(1))),
        Type::Union(all) => {
            let depth = if all.len() > 2 { 0 } else { depth };
            all.iter().map(|one| of_type(doc, one, depth)).collect::<Vec<_>>().join(" | ")
        }
        Type::Named(name) if depth == 0 => name.clone(),
        Type::Named(name) => match doc.component(name).map(|schema| Type::read(doc, schema)) {
            Some(target) => format!("{name} {}", of_type(doc, &target, depth)),
            None => name.clone(),
        },
        Type::Object(_) if depth == 0 => "object".to_owned(),
        Type::Object(object) => {
            let field = |field: &crate::Field| {
                let mark = if field.required { "" } else { "?" };
                format!("{}{mark}: {}", field.name, of_type(doc, &field.ty, depth - 1))
            };
            let mut fields: Vec<String> = object.fields.iter().take(FIELDS).map(field).collect();
            if object.fields.len() > FIELDS {
                fields.push(format!("… {} more", object.fields.len() - FIELDS));
            }
            format!("{{{}}}", fields.join(", "))
        }
    }
}
