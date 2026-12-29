//! What a method takes and returns, before any language.

use abracadapi_spec::{
    Body, BodyKind, Document, Field, Location, Object, Operation, ReplyKind, Style, Type, summary,
};

use crate::{Named, snake};

/// The longest description of an argument.
const ABOUT: usize = 200;

pub struct Method<'a> {
    /// In `snake_case`, as in `Named`.
    pub name: String,
    pub operation: &'a Operation,
    /// Those of the path first, in its order, and the required ones before the rest.
    pub arguments: Vec<Argument>,
    pub reply: Reply,
    /// Whether the fields of the body are arguments of their own.
    pub body_is_open: bool,
}

#[derive(Debug, Clone)]
pub struct Argument {
    /// In `snake_case`. It may be a reserved word, or be twice.
    pub name: String,
    /// In the request.
    pub wire: String,
    pub ty: Type,
    pub required: bool,
    pub about: String,
    pub place: Place,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    In(Location, Style),
    /// A field of the body, or the whole body when it is not open.
    Body,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Nothing,
    Text,
    Bytes,
    Json(Type),
    /// Server-sent events of this type.
    Events(Type),
    /// A list of these items, with the next page in the `Link` header.
    Linked(Type),
    /// `{"data": [...], "has_more": true}`, and the next page starts after the last id.
    Cursor {
        page: Type,
        item: Type,
        parameter: &'static str,
    },
}

impl Argument {
    pub fn is_in_path(&self) -> bool {
        matches!(self.place, Place::In(Location::Path, _))
    }
}

impl<'a> Method<'a> {
    pub fn new(doc: &Document, named: Named<'a>) -> Self {
        let Named { name, operation } = named;
        let mut arguments: Vec<Argument> = Vec::new();
        for parameter in &operation.parameters {
            arguments.push(Argument {
                name: snake(&parameter.name),
                wire: parameter.name.clone(),
                ty: Type::read(doc, &parameter.schema),
                required: parameter.required,
                about: summary(&parameter.description, ABOUT),
                place: Place::In(parameter.location, parameter.style),
            });
        }
        let body = operation.body.as_ref();
        let (fields, body_is_open) = body.map(|body| of_body(doc, body)).unwrap_or_default();
        arguments.extend(fields);
        // A path is always complete, whatever the document says.
        arguments.iter_mut().filter(|one| one.is_in_path()).for_each(|one| one.required = true);
        arguments.sort_by_key(|one| {
            let place =
                operation.path.find(&format!("{{{}}}", one.wire)).filter(|_| one.is_in_path());
            (!one.is_in_path(), place, !one.required)
        });
        Self { name, operation, arguments, reply: reply(doc, operation), body_is_open }
    }

    /// The header with a key that makes the call safe to repeat, if the operation has one.
    /// An SDK writes it when the person does not, so it stops being required.
    pub fn take_key(&mut self) -> Option<String> {
        let is_key = |one: &&mut Argument| {
            matches!(one.place, Place::In(Location::Header, _))
                && one.wire.to_ascii_lowercase().ends_with("idempotency-key")
        };
        let key = self.arguments.iter_mut().find(is_key)?;
        key.required = false;
        Some(key.wire.clone())
    }
}

/// The fields of a type that is an object, by name or written there.
pub fn fields_of(doc: &Document, ty: &Type) -> Option<Object> {
    match ty {
        Type::Object(object) => Some(object.clone()),
        Type::Named(name) => match Type::read(doc, doc.component(name)?) {
            Type::Object(object) => Some(object),
            _ => None,
        },
        _ => None,
    }
}

/// One argument per field when the body is an object; if not, `body`.
fn of_body(doc: &Document, body: &Body) -> (Vec<Argument>, bool) {
    let ty = Type::read(doc, &body.schema);
    let fields = fields_of(doc, &ty).filter(|_| body.kind != BodyKind::Raw);
    let Some(object) = fields else {
        let whole = Argument {
            name: "body".to_owned(),
            wire: String::new(),
            ty: if body.kind == BodyKind::Raw { Type::Any } else { ty },
            required: body.required,
            about: String::new(),
            place: Place::Body,
        };
        return (vec![whole], false);
    };
    let argument = |field: Field| Argument {
        name: snake(&field.name),
        ty: field.ty,
        required: field.required && body.required,
        about: summary(&field.description, ABOUT),
        wire: field.name,
        place: Place::Body,
    };
    (object.fields.into_iter().map(argument).collect(), true)
}

fn reply(doc: &Document, operation: &Operation) -> Reply {
    let ty = Type::read(doc, &operation.reply.schema);
    match operation.reply.kind {
        ReplyKind::Empty => Reply::Nothing,
        ReplyKind::Text => Reply::Text,
        ReplyKind::Binary => Reply::Bytes,
        ReplyKind::Events => Reply::Events(ty),
        ReplyKind::Json if operation.method == "GET" => pages(doc, operation, ty),
        ReplyKind::Json => Reply::Json(ty),
    }
}

fn pages(doc: &Document, operation: &Operation, ty: Type) -> Reply {
    let has = |names: &[&str]| {
        operation.parameters.iter().any(|parameter| names.contains(&parameter.name.as_str()))
    };
    if let (Type::List(item), true) = (&ty, has(&["page", "per_page"])) {
        return Reply::Linked((**item).clone());
    }
    let item = fields_of(doc, &ty).and_then(|object| cursor_item(&object.fields));
    match item.filter(|_| has(&["starting_after"])) {
        Some(item) => Reply::Cursor { page: ty, item, parameter: "starting_after" },
        None => Reply::Json(ty),
    }
}

/// The items of `{"data": [...], "has_more": true}`.
fn cursor_item(fields: &[Field]) -> Option<Type> {
    let field = |name: &str| fields.iter().find(|field| field.name == name && field.required);
    match (&field("data")?.ty, &field("has_more")?.ty) {
        (Type::List(item), Type::Bool) => Some((**item).clone()),
        _ => None,
    }
}
