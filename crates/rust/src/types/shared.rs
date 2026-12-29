//! Documents write the same object in each operation that takes it. Here it is one
//! type, with the name of the first place: less code, and a value serves in all.

use abracadapi_spec::Type;

use super::{Kind, Side, Spot, Types};

/// The name of a type that has none in the document.
#[derive(Clone, Copy)]
pub struct Hint<'h> {
    /// The type that mentions it.
    pub parent: &'h str,
    /// The field, or nothing for a type that is only of this place.
    pub field: &'h str,
}

impl<'h> Hint<'h> {
    /// For what is inside a list.
    pub fn inside(self, field: &'h str) -> Self {
        Self { field, ..self }
    }
}

impl Types<'_> {
    /// What two types without a name have in common to be the same one: the file, the
    /// field and everything inside but the descriptions.
    pub(super) fn sharing_key(&mut self, kind: &Kind, hint: Hint, spot: Spot) -> Option<String> {
        if hint.field.is_empty() {
            return None;
        }
        // In a definition that contains itself some of the definitions inside go in a
        // box, so a type that has them is only for it.
        let owner = spot.owner.filter(|_| self.graph.has_definitions(kind));
        let owner = owner.filter(|owner| self.graph.is_cycle(owner, owner));
        let side = if spot.side == Side::Models { 'm' } else { 'p' };
        let mut key = format!("{side} {} {}", owner.unwrap_or_default(), hint.field);
        write_kind(kind, &mut key);
        Some(key)
    }
}

fn write_kind(kind: &Kind, out: &mut String) {
    match kind {
        Kind::Struct(object) => write_type(&Type::Object(object.clone()), out),
        Kind::List(item) | Kind::Map(item) => {
            out.push(if matches!(kind, Kind::List(_)) { '[' } else { '{' });
            write_type(item, out);
        }
        Kind::Choice(options) => options.iter().for_each(|option| {
            out.push('|');
            write_kind(option, out);
        }),
        simple => out.push_str(&format!("{simple:?}")),
    }
}

fn write_type(ty: &Type, out: &mut String) {
    match ty {
        Type::Object(object) => {
            out.push('(');
            for field in &object.fields {
                out.push_str(&format!("{:?}{}", field.name, u8::from(field.required)));
                write_type(&field.ty, out);
            }
            out.push(')');
        }
        Type::List(item) | Type::Map(item) => {
            out.push(if matches!(ty, Type::List(_)) { '[' } else { '{' });
            write_type(item, out);
        }
        Type::Union(options) => {
            out.push('<');
            options.iter().for_each(|option| write_type(option, out));
            out.push('>');
        }
        simple => out.push_str(&format!("{simple:?}")),
    }
}
