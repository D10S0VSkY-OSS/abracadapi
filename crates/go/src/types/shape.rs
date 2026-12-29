//! What a definition of the document is once written in Go.

use std::{collections::HashSet, rc::Rc};

use abracadapi_spec::{Object, Type};
use serde_json::Value;

use super::Types;

#[derive(Clone)]
pub struct Shape {
    /// Without `null`.
    pub ty: Type,
    pub is_null: bool,
    /// Whether the type is written in the places that mention it, without a name.
    pub is_inline: bool,
}

/// Without `null`, and whether it had it.
fn without_null(ty: Type) -> (Type, bool) {
    let Type::Union(mut options) = ty else { return (ty, false) };
    let count = options.len();
    options.retain(|option| *option != Type::Null);
    let is_null = options.len() < count;
    (if options.len() == 1 { options.remove(0) } else { Type::Union(options) }, is_null)
}

pub fn is_text(value: &Value) -> bool {
    value.is_string()
}

impl Types<'_> {
    pub(super) fn shape(&mut self, name: &str) -> Rc<Shape> {
        if let Some(shape) = self.shapes.get(name) {
            return shape.clone();
        }
        // A definition that is only another name for itself stays loose.
        let loose = Shape { ty: Type::Any, is_null: false, is_inline: true };
        self.shapes.insert(name.to_owned(), Rc::new(loose));
        let schema = self.doc.component(name);
        let ty = schema.map_or(Type::Any, |schema| Type::read(self.doc, schema));
        let (ty, is_null) = self.simplify(ty);
        let is_inline = match &ty {
            Type::Object(_) | Type::Union(_) | Type::List(_) | Type::Map(_) => false,
            Type::Literal(values) => {
                !(values.iter().all(is_text) || values.iter().all(Value::is_i64))
            }
            _ => true,
        };
        let shape = Rc::new(Shape { ty, is_null, is_inline });
        self.shapes.insert(name.to_owned(), shape.clone());
        shape
    }

    /// Opens the definitions that are inline, and joins the options of a union that are
    /// one type in Go. Says whether it may be `null`.
    pub(super) fn simplify(&mut self, ty: Type) -> (Type, bool) {
        let (ty, mut is_null) = without_null(ty);
        let options = match ty {
            Type::Union(options) => options,
            one => vec![one],
        };
        let mut found: Vec<Type> = Vec::new();
        for option in options {
            let (option, has_null) = self.open(option);
            is_null |= has_null;
            let inside = if let Type::Union(inside) = option { inside } else { vec![option] };
            inside.into_iter().for_each(|one| add(&mut found, one));
        }
        if found.contains(&Type::Any) || found.is_empty() {
            return (Type::Any, is_null);
        }
        // The type of a list of texts takes any text, and it has names for the known ones.
        if found.iter().any(|one| self.is_list_of_texts(one)) {
            found.retain(|one| *one != Type::Text);
        }
        (if found.len() == 1 { found.remove(0) } else { Type::Union(found) }, is_null)
    }

    fn is_list_of_texts(&mut self, ty: &Type) -> bool {
        match ty {
            Type::Named(name) => {
                let shape = self.shape(name);
                self.is_list_of_texts(&shape.ty)
            }
            Type::Literal(values) => values.iter().all(is_text),
            _ => false,
        }
    }

    fn open(&mut self, option: Type) -> (Type, bool) {
        let Type::Named(name) = &option else { return (option, false) };
        let shape = self.shape(name);
        if shape.is_inline { (shape.ty.clone(), shape.is_null) } else { (option, shape.is_null) }
    }

    /// Whether the type is another one when it is sent than when it is received.
    pub(super) fn has_sides(&mut self, ty: &Type, seen: &mut HashSet<String>) -> bool {
        match ty {
            Type::Object(_) | Type::Union(_) | Type::Bytes | Type::DateTime => true,
            Type::List(item) | Type::Map(item) => self.has_sides(item, seen),
            Type::Named(name) if seen.insert(name.clone()) => {
                let shape = self.shape(name);
                self.has_sides(&shape.ty, seen)
            }
            _ => false,
        }
    }

    /// Whether a value of the type always has one of the definition inside, which Go only
    /// accepts through a pointer.
    pub(super) fn holds(&mut self, ty: &Type, target: &str, seen: &mut HashSet<String>) -> bool {
        match ty {
            Type::Named(name) if name == target => true,
            Type::Named(name) if seen.insert(name.clone()) => {
                let shape = self.shape(name);
                !shape.is_null && self.holds(&shape.ty, target, seen)
            }
            Type::Object(Object { fields }) => {
                fields.iter().any(|field| field.required && self.holds(&field.ty, target, seen))
            }
            _ => false,
        }
    }
}

/// Adds an option, unless another one already takes its values.
fn add(found: &mut Vec<Type>, option: Type) {
    let is_covered = |old: &Type| match (old, &option) {
        (Type::Text, Type::Date | Type::DateTime | Type::Bytes) => true,
        (Type::Float, Type::Int) => true,
        (old, new) => old == new,
    };
    let covers = |old: &Type| match (&option, old) {
        (Type::Text, Type::Date | Type::DateTime | Type::Bytes) => true,
        (new, old) => *new == Type::Float && *old == Type::Int,
    };
    if found.iter().any(is_covered) {
        return;
    }
    found.retain(|old| !covers(old));
    found.push(option);
}
