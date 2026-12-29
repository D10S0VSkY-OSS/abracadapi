//! The types of the SDK: what the API returns and what it takes.

mod literal;
mod object;
mod shape;
mod union;

use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    rc::Rc,
};

use abracadapi_spec::{Document, Type, summary};
use serde_json::Value;

use crate::{
    names::{Scope, exported},
    runtime,
};
use shape::Shape;

pub use object::{Odd, fits_in_tag, tag};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// What the API returns, open to fields that the document does not list.
    Output,
    /// What it takes: a value may be left out.
    Input,
}

/// Where a type is written.
#[derive(Clone)]
pub struct Place {
    /// The name for a type without one.
    pub hint: String,
    pub side: Side,
    /// The definition that has it inside, to find the types that hold themselves.
    pub owner: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Simple,
    Struct,
    /// It can already be `nil`.
    Nilable,
}

/// A type as Go writes it.
#[derive(Debug, Clone)]
pub struct Written {
    text: String,
    is_null: bool,
    kind: Kind,
}

impl Written {
    fn new(text: impl Into<String>, kind: Kind) -> Self {
        Self { text: text.into(), is_null: false, kind }
    }

    fn pointer_if(&self, needed: bool) -> String {
        let needed = needed && self.kind != Kind::Nilable;
        if needed { format!("*{}", self.text) } else { self.text.clone() }
    }

    /// Inside a list, or of a value that is always there.
    pub fn plain(&self) -> String {
        self.pointer_if(self.is_null)
    }

    /// Of what a method returns.
    pub fn reply(&self) -> String {
        self.pointer_if(self.is_null || self.kind == Kind::Struct)
    }

    /// Of a value to send.
    pub fn given(&self, required: bool) -> String {
        if required { self.plain() } else { format!("Optional[{}]", self.text) }
    }
}

/// A piece of `types.go` or `params.go`.
pub struct Declaration {
    pub name: String,
    pub side: Side,
    pub code: String,
}

struct Pending {
    name: String,
    ty: Type,
    about: String,
    place: Place,
}

pub struct Types<'a> {
    doc: &'a Document,
    /// Every name of the package.
    pub scope: Scope,
    /// The name of each definition of the document.
    named: HashMap<String, String>,
    /// The names of the definitions that somebody uses.
    used: HashMap<(String, Side), String>,
    shapes: HashMap<String, Rc<Shape>>,
    /// The names of the types that serve in several places, by what they are.
    shared: HashMap<String, String>,
    pending: VecDeque<Pending>,
    /// The files of the runtime that the types need.
    pub files: BTreeSet<&'static str>,
}

impl<'a> Types<'a> {
    pub fn new(doc: &'a Document) -> Self {
        let ours = runtime::names();
        let mut scope = Scope::new(&ours);
        let schemas = doc.root().pointer("/components/schemas").and_then(Value::as_object);
        // The definitions choose first: people know their names from the document.
        let one = |name: &String| {
            let written = exported(name);
            let written =
                if ours.contains(&written.as_str()) { format!("{written}Model") } else { written };
            (name.clone(), scope.unique(&written))
        };
        let named = schemas.into_iter().flat_map(|all| all.keys()).map(one).collect();
        Self {
            doc,
            scope,
            named,
            used: HashMap::new(),
            shapes: HashMap::new(),
            shared: HashMap::new(),
            pending: VecDeque::new(),
            files: BTreeSet::new(),
        }
    }

    pub fn doc(&self) -> &'a Document {
        self.doc
    }

    /// The type of an argument or an answer.
    pub fn outside(&mut self, ty: &Type, hint: &str, side: Side) -> Written {
        self.write(ty, &Place { hint: hint.to_owned(), side, owner: None })
    }

    fn write(&mut self, ty: &Type, place: &Place) -> Written {
        let is_output = place.side == Side::Output;
        let simple = |text: &str| Written::new(text, Kind::Simple);
        match ty {
            Type::Any | Type::Null => Written::new("any", Kind::Nilable),
            Type::Bool => simple("bool"),
            Type::Int => simple("int64"),
            Type::Float => simple("float64"),
            Type::Text | Type::Date => simple("string"),
            Type::Bytes if is_output => simple("string"),
            Type::Bytes => {
                self.files.insert("upload.go");
                simple("Upload")
            }
            Type::DateTime if is_output => {
                self.files.insert("time.go");
                simple("Time")
            }
            Type::DateTime => simple("time.Time"),
            Type::Literal(values) => self.write_literal(values, &place.hint),
            Type::List(item) => {
                let item = self.write(item, &place.inside("Item")).plain();
                Written::new(format!("[]{item}"), Kind::Nilable)
            }
            Type::Map(item) => {
                let item = self.write(item, &place.inside("Value")).plain();
                Written::new(format!("map[string]{item}"), Kind::Nilable)
            }
            Type::Named(name) => self.write_named(name, place),
            Type::Object(_) => {
                let name = self.scope.unique(&place.name());
                self.later(name.clone(), ty.clone(), String::new(), place.clone());
                Written::new(name, Kind::Struct)
            }
            Type::Union(options) => self.write_union(options, place),
        }
    }

    fn later(&mut self, name: String, ty: Type, about: String, place: Place) {
        self.pending.push_back(Pending { name, ty, about, place });
    }

    fn write_named(&mut self, name: &str, place: &Place) -> Written {
        let shape = self.shape(name);
        if shape.is_inline {
            let hint = self.named.get(name).cloned().unwrap_or_else(|| exported(name));
            let mut written = self.write(&shape.ty, &Place { hint, ..place.clone() });
            written.is_null |= shape.is_null;
            return written;
        }
        let kind = match &shape.ty {
            Type::List(_) | Type::Map(_) => Kind::Nilable,
            Type::Literal(_) => Kind::Simple,
            _ => Kind::Struct,
        };
        // A type that is the same in both directions is written once.
        let has_sides = self.has_sides(&shape.ty, &mut HashSet::new());
        let side = if has_sides { place.side } else { Side::Output };
        let text = self.name_of(name, side, &shape.ty);
        Written { text, is_null: shape.is_null, kind }
    }

    fn name_of(&mut self, definition: &str, side: Side, ty: &Type) -> String {
        let key = (definition.to_owned(), side);
        if let Some(name) = self.used.get(&key) {
            return name.clone();
        }
        let base = self.named.get(definition).cloned().unwrap_or_else(|| exported(definition));
        let name = match side {
            Side::Output => base.clone(),
            Side::Input => self.scope.unique(&format!("{base}Param")),
        };
        self.used.insert(key, name.clone());
        let schema = self.doc.component(definition);
        let about = schema.and_then(|schema| schema.get("description")?.as_str());
        let about = summary(about.unwrap_or_default(), 300);
        let place = Place { hint: base, side, owner: Some(definition.to_owned()) };
        self.later(name.clone(), ty.clone(), about, place);
        name
    }

    /// Every type that somebody used.
    pub fn finish(&mut self) -> Vec<Declaration> {
        let mut all = Vec::new();
        while let Some(Pending { name, ty, about, place }) = self.pending.pop_front() {
            let code = match &ty {
                Type::Object(object) => self.object(&name, object, &about, &place),
                Type::Union(options) => self.union(&name, options, &about, &place),
                Type::Literal(values) => literal::write(&name, values, &about, &mut self.scope),
                _ => {
                    let target = self.write(&ty, &place).plain();
                    let about = crate::text::comment(&[about], "");
                    format!("{about}type {name} {target}\n")
                }
            };
            all.push(Declaration { name, side: place.side, code });
        }
        all
    }
}

impl Place {
    fn inside(&self, part: &str) -> Self {
        Self { hint: format!("{}{part}", self.hint), ..self.clone() }
    }

    /// The name of a type that the document does not name.
    fn name(&self) -> String {
        match self.side {
            Side::Output => self.hint.clone(),
            Side::Input => format!("{}Param", self.hint),
        }
    }
}
