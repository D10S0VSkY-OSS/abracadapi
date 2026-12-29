//! What each definition of the document is in Rust, and which ones contain themselves.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use abracadapi_spec::{Document, Object, Type};
use serde_json::Value;

pub struct Graph<'a> {
    pub doc: &'a Document,
    shapes: HashMap<String, Rc<Shape>>,
    /// The definitions that each one contains by value, near or far.
    inside: HashMap<String, Rc<HashSet<String>>>,
}

/// A type without its `null`, and without the names that are only another name.
#[derive(Debug, Clone)]
pub struct Shape {
    pub kind: Kind,
    pub nullable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Any,
    Bool,
    Int,
    Float,
    Text,
    /// Texts that the document lists, two or more.
    Words(Vec<String>),
    List(Type),
    Map(Type),
    Struct(Object),
    /// A definition that has a type of its own.
    Named(String),
    Choice(Vec<Kind>),
}

impl<'a> Graph<'a> {
    pub fn new(doc: &'a Document) -> Self {
        Self { doc, shapes: HashMap::new(), inside: HashMap::new() }
    }

    pub fn shape(&mut self, ty: &Type) -> Shape {
        let options = options_of(ty);
        if let [Type::Named(name)] = options.as_slice() {
            let target = self.definition(name);
            let has_own_type = matches!(
                target.kind,
                Kind::Struct(_) | Kind::Words(_) | Kind::List(_) | Kind::Map(_) | Kind::Choice(_)
            );
            return Shape {
                kind: if has_own_type { Kind::Named(name.clone()) } else { target.kind.clone() },
                nullable: target.nullable || is_nullable(ty),
            };
        }
        let mut options = Options::default();
        self.collect(ty, &mut options, &mut Vec::new());
        options.finish(|kind| self.rank(kind))
    }

    /// The type of a definition. One that is only another name for itself, or a list
    /// of itself, is anything.
    pub fn definition(&mut self, name: &str) -> Rc<Shape> {
        if let Some(shape) = self.shapes.get(name) {
            return Rc::clone(shape);
        }
        let any = Rc::new(Shape { kind: Kind::Any, nullable: false });
        // What it finds while it is not known, if it comes back here.
        self.shapes.insert(name.to_owned(), Rc::clone(&any));
        let Some(schema) = self.doc.component(name) else { return any };
        let mut shape = self.shape(&Type::read(self.doc, schema));
        if self.is_endless(name, &shape.kind) {
            shape.kind = Kind::Any;
        }
        let shape = Rc::new(shape);
        self.shapes.insert(name.to_owned(), Rc::clone(&shape));
        shape
    }

    /// The only text that a type takes, if the document gives just one.
    pub fn constant(&self, ty: &Type) -> Option<String> {
        self.words_of(ty).filter(|words| words.len() == 1)?.pop()
    }

    /// The texts that the document lists for a type.
    pub fn words_of(&self, ty: &Type) -> Option<Vec<String>> {
        let mut ty = ty.clone();
        for _ in 0..32 {
            match ty {
                Type::Literal(values) => {
                    let text = |value: &Value| value.as_str().map(str::to_owned);
                    return values.iter().map(text).collect();
                }
                Type::Named(name) => ty = Type::read(self.doc, self.doc.component(&name)?),
                _ => return None,
            }
        }
        None
    }

    /// Adds the options of a type: those of a union, and those of the unions inside.
    fn collect(&mut self, ty: &Type, options: &mut Options, seen: &mut Vec<String>) {
        match ty {
            Type::Null => options.nullable = true,
            Type::Any => options.add(Kind::Any),
            Type::Bool => options.add(Kind::Bool),
            Type::Int => options.add(Kind::Int),
            Type::Float => options.add(Kind::Float),
            Type::Text | Type::DateTime | Type::Date | Type::Bytes => options.add(Kind::Text),
            Type::Literal(values) => options.add(words(values)),
            Type::List(item) => options.add(Kind::List((**item).clone())),
            Type::Map(item) => options.add(Kind::Map((**item).clone())),
            Type::Object(object) => options.add(Kind::Struct(object.clone())),
            Type::Union(all) => all.iter().for_each(|one| self.collect(one, options, seen)),
            Type::Named(name) => self.collect_named(name, options, seen),
        }
    }

    fn collect_named(&mut self, name: &str, options: &mut Options, seen: &mut Vec<String>) {
        let Some(schema) = self.doc.component(name) else { return options.add(Kind::Any) };
        let ty = Type::read(self.doc, schema);
        let has_own_type = match options_of(&ty).as_slice() {
            [Type::Object(_) | Type::List(_) | Type::Map(_)] => true,
            [Type::Literal(values)] => matches!(words(values), Kind::Words(_)),
            _ => false,
        };
        if has_own_type {
            options.nullable |= is_nullable(&ty);
            options.add(Kind::Named(name.to_owned()));
        } else if !seen.iter().any(|one| one == name) {
            seen.push(name.to_owned());
            self.collect(&ty, options, seen);
        }
    }

    /// The options of a union are tried in order: first those that ask for more.
    fn rank(&mut self, kind: &Kind) -> (u8, Reverse<usize>) {
        let required = |object: &Object| object.fields.iter().filter(|one| one.required).count();
        match kind {
            Kind::Float => (1, Reverse(0)),
            Kind::Struct(object) => (2, Reverse(required(object))),
            Kind::Named(name) => match &self.definition(name).kind {
                Kind::Struct(object) => (2, Reverse(required(object))),
                Kind::Map(_) => (3, Reverse(0)),
                _ => (0, Reverse(0)),
            },
            Kind::Map(_) => (3, Reverse(0)),
            _ => (0, Reverse(0)),
        }
    }

    /// Whether a list or a map holds only itself, which Rust cannot write.
    fn is_endless(&self, name: &str, kind: &Kind) -> bool {
        let (Kind::List(item) | Kind::Map(item)) = kind else { return false };
        let mut item = item.clone();
        for _ in 0..32 {
            item = match item {
                Type::List(inner) | Type::Map(inner) => *inner,
                Type::Named(other) if other == name => return true,
                Type::Named(other) => match self.doc.component(&other) {
                    Some(schema) => Type::read(self.doc, schema),
                    None => return false,
                },
                other => match options_of(&other).as_slice() {
                    [one] if **one != other => (*one).clone(),
                    _ => return false,
                },
            };
        }
        true
    }

    /// Whether a value of `outer` has another `outer` in one of its `inner` fields.
    pub fn is_cycle(&mut self, outer: &str, inner: &str) -> bool {
        if let Some(inside) = self.inside.get(inner) {
            return inside.contains(outer);
        }
        let mut found = HashSet::new();
        let mut pending = vec![inner.to_owned()];
        while let Some(name) = pending.pop() {
            if let Kind::Struct(object) = &self.definition(&name).kind {
                let all = object.fields.iter().flat_map(|field| self.by_value(&field.ty));
                pending.extend(all.filter(|one| !found.contains(one)).collect::<Vec<_>>());
            }
            found.insert(name);
        }
        let is_cycle = found.contains(outer);
        self.inside.insert(inner.to_owned(), Rc::new(found));
        is_cycle
    }

    /// Whether a type holds some definition without a list in between.
    pub fn has_definitions(&mut self, kind: &Kind) -> bool {
        let Kind::Struct(object) = kind else { return false };
        object.fields.iter().any(|field| !self.by_value(&field.ty).is_empty())
    }

    /// The definitions with fields that a field holds without a list in between.
    fn by_value(&mut self, ty: &Type) -> Vec<String> {
        match self.shape(ty).kind {
            Kind::Named(name) => vec![name],
            Kind::Struct(object) => {
                object.fields.iter().flat_map(|field| self.by_value(&field.ty)).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// The options of a type, without `null`.
fn options_of(ty: &Type) -> Vec<&Type> {
    let all = if let Type::Union(all) = ty { all.as_slice() } else { std::slice::from_ref(ty) };
    all.iter().filter(|one| **one != Type::Null).collect()
}

fn is_nullable(ty: &Type) -> bool {
    matches!(ty, Type::Union(all) if all.contains(&Type::Null))
}

#[derive(Default)]
struct Options {
    all: Vec<Kind>,
    nullable: bool,
}

impl Options {
    fn add(&mut self, kind: Kind) {
        if !self.all.contains(&kind) {
            self.all.push(kind);
        }
    }

    fn finish(mut self, rank: impl FnMut(&Kind) -> (u8, Reverse<usize>)) -> Shape {
        // A list of words also takes any other text.
        if self.all.iter().any(|kind| matches!(kind, Kind::Words(_))) {
            self.all.retain(|kind| *kind != Kind::Text);
        }
        let kind = match self.all.as_slice() {
            [] => Kind::Any,
            all if all.contains(&Kind::Any) => Kind::Any,
            [one] => one.clone(),
            _ => {
                self.all.sort_by_cached_key(rank);
                Kind::Choice(self.all)
            }
        };
        Shape { kind, nullable: self.nullable }
    }
}

fn words(values: &[Value]) -> Kind {
    let texts: Vec<String> = values.iter().filter_map(Value::as_str).map(str::to_owned).collect();
    match values.first() {
        Some(Value::String(_)) if texts.len() == values.len() => match texts.len() {
            1 => Kind::Text,
            _ => Kind::Words(texts),
        },
        Some(Value::Number(_)) if values.iter().all(Value::is_i64) => Kind::Int,
        Some(Value::Bool(_)) if values.iter().all(Value::is_boolean) => Kind::Bool,
        _ => Kind::Any,
    }
}
