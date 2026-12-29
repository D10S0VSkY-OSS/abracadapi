use std::collections::HashSet;

use abracadapi_spec::{Document, Field, Object, Type, outline::of_type};
use serde_json::Value;

use crate::{Change, Level, code};

/// Definitions that only name another are followed this far.
const MAX_HOPS: usize = 8;

/// What is safe for a value that is sent breaks one that is returned, and the reverse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Way {
    Sent,
    Returned,
}

pub struct Types<'a> {
    old: &'a Document,
    new: &'a Document,
    pub changes: Vec<Change>,
    /// Definitions are compared once per way: many operations share them, and some contain
    /// themselves.
    seen: HashSet<(String, String, Way)>,
    pending: Vec<(String, String, Way)>,
}

impl<'a> Types<'a> {
    pub fn new(old: &'a Document, new: &'a Document) -> Self {
        Self { old, new, changes: Vec::new(), seen: HashSet::new(), pending: Vec::new() }
    }

    pub fn add(&mut self, level: Level, text: String) {
        self.changes.push(Change { level, text });
    }

    /// The changes, after those of the definitions that were found on the way.
    pub fn finish(mut self) -> Vec<Change> {
        while let Some((old, new, way)) = self.pending.pop() {
            let one = resolve(self.old, &Type::Named(old.clone()));
            let other = resolve(self.new, &Type::Named(new));
            self.compare(&one, &other, &old, way);
        }
        self.changes
    }

    pub fn required(&mut self, old: bool, new: bool, place: &str, way: Way) {
        let (level, text) = match (old, new, way) {
            (false, true, Way::Sent) => (Level::Breaking, "is now required"),
            (true, false, Way::Sent) => (Level::New, "is now optional"),
            (true, false, Way::Returned) => (Level::Breaking, "may now be missing"),
            (false, true, Way::Returned) => (Level::Other, "is now always there"),
            _ => return,
        };
        self.add(level, format!("{} {text}", code(place)));
    }

    pub fn is_new(&mut self, required: bool, place: &str, way: Way) {
        let (level, text) = match required && way == Way::Sent {
            true => (Level::Breaking, "is new and required"),
            false => (Level::New, "is new"),
        };
        self.add(level, format!("{} {text}", code(place)));
    }

    pub fn compare(&mut self, old: &Type, new: &Type, place: &str, way: Way) {
        let (olds, mut news) = (options(old), options(new));
        let is_one = |all: &[&Type]| all.iter().filter(|one| ***one != Type::Null).count() == 1;
        let single = is_one(&olds) && is_one(&news);
        let mut left = Vec::new();
        for one in olds {
            let found = news.iter().position(|other| one == *other || is_same_name(one, other));
            match found {
                Some(at) => self.pair(one, news.remove(at), place, way),
                None => left.push(one),
            }
        }
        left.retain(|one| {
            let found = news.iter().position(|other| self.is_alike(one, other, single));
            found.map(|at| self.pair(one, news.remove(at), place, way)).is_none()
        });
        self.unpaired(&left, &news, place, way);
    }

    /// Whether two options are the same one with changes inside.
    fn is_alike(&self, old: &Type, new: &Type, single: bool) -> bool {
        let both_named = matches!((old, new), (Type::Named(_), Type::Named(_)));
        let (old, new) = (resolve(self.old, old), resolve(self.new, new));
        (single || !both_named) && std::mem::discriminant(&old) == std::mem::discriminant(&new)
    }

    fn pair(&mut self, old: &Type, new: &Type, place: &str, way: Way) {
        match (old, new) {
            (Type::Named(one), Type::Named(other)) => self.named(one, other, way),
            (Type::Named(_), _) | (_, Type::Named(_)) => {
                let (old, new) = (resolve(self.old, old), resolve(self.new, new));
                let is_open = matches!(old, Type::Named(_)) || matches!(new, Type::Named(_));
                if !is_open {
                    self.compare(&old, &new, place, way);
                }
            }
            (Type::List(one), Type::List(other)) => {
                self.compare(one, other, &format!("{place}[]"), way);
            }
            (Type::Map(one), Type::Map(other)) => {
                self.compare(one, other, &format!("{place}.*"), way);
            }
            (Type::Object(one), Type::Object(other)) => self.fields(one, other, place, way),
            (Type::Literal(one), Type::Literal(other)) => self.values(one, other, place, way),
            _ => {}
        }
    }

    fn named(&mut self, old: &str, new: &str, way: Way) {
        let key = (old.to_owned(), new.to_owned(), way);
        if !self.seen.insert(key.clone()) {
            return;
        }
        if old != new && self.new.component(old).is_none() {
            let text = format!("The type {} is now called {}", code(old), code(new));
            self.add(Level::Breaking, text);
        }
        self.pending.push(key);
    }

    fn fields(&mut self, old: &Object, new: &Object, place: &str, way: Way) {
        let find = |all: &'_ Object, name: &str| -> Option<Field> {
            all.fields.iter().find(|field| field.name == name).cloned()
        };
        for field in &old.fields {
            let place = format!("{place}.{}", field.name);
            let Some(other) = find(new, &field.name) else {
                self.add(Level::Breaking, format!("{} was removed", code(&place)));
                continue;
            };
            self.required(field.required, other.required, &place, way);
            self.compare(&field.ty, &other.ty, &place, way);
        }
        for field in new.fields.iter().filter(|field| find(old, &field.name).is_none()) {
            self.is_new(field.required, &format!("{place}.{}", field.name), way);
        }
    }

    fn values(&mut self, old: &[Value], new: &[Value], place: &str, way: Way) {
        for value in old.iter().filter(|value| !new.contains(value)) {
            let (level, text) = match way {
                Way::Sent => (Level::Breaking, "no longer accepts"),
                Way::Returned => (Level::Other, "no longer returns"),
            };
            self.add(level, format!("{} {text} {}", code(place), code(&value.to_string())));
        }
        // The SDKs keep a value that they do not know, so a new one does not break them.
        for value in new.iter().filter(|value| !old.contains(value)) {
            let text = format!("{} has a new value, {}", code(place), code(&value.to_string()));
            self.add(Level::New, text);
        }
    }

    fn unpaired(&mut self, old: &[&Type], new: &[&Type], place: &str, way: Way) {
        let name = |doc: &Document, all: &[&Type]| {
            let names: Vec<String> = all.iter().map(|one| of_type(doc, one, 0)).collect();
            code(&names.join(" | "))
        };
        let (from, to) = match way {
            Way::Sent => (old, new),
            Way::Returned => (new, old),
        };
        let is_safe = from.iter().all(|one| to.iter().any(|other| fits(one, other)));
        let level = if is_safe { Level::Other } else { Level::Breaking };
        let (place, before, after) = (code(place), name(self.old, old), name(self.new, new));
        match (old.is_empty(), new.is_empty(), way) {
            (true, true, _) => {}
            (true, false, Way::Sent) => {
                self.add(Level::New, format!("{place} also accepts {after}"));
            }
            (true, false, Way::Returned) => {
                self.add(Level::Breaking, format!("{place} can now be {after}"));
            }
            (false, true, Way::Sent) => {
                self.add(Level::Breaking, format!("{place} no longer accepts {before}"));
            }
            (false, true, Way::Returned) => {
                self.add(Level::Other, format!("{place} is no longer {before}"));
            }
            _ => self.add(level, format!("{place} was {before} and is now {after}")),
        }
    }
}

fn options(ty: &Type) -> Vec<&Type> {
    match ty {
        Type::Union(all) => all.iter().collect(),
        one => vec![one],
    }
}

fn is_same_name(one: &Type, other: &Type) -> bool {
    matches!((one, other), (Type::Named(one), Type::Named(other)) if one == other)
}

/// Whether every value of `from` is also one of `to`.
fn fits(from: &Type, to: &Type) -> bool {
    match (from, to) {
        (_, Type::Any) | (Type::Int, Type::Float) => true,
        (Type::Literal(values), Type::Text) => values.iter().all(Value::is_string),
        (Type::Literal(values), Type::Int | Type::Float) => values.iter().all(Value::is_i64),
        (Type::Date | Type::DateTime, Type::Text) => true,
        _ => from == to,
    }
}

/// What a name stands for. It is still a name when it stands for itself or for nothing.
fn resolve(doc: &Document, ty: &Type) -> Type {
    let mut ty = ty.clone();
    for _ in 0..MAX_HOPS {
        let Type::Named(name) = &ty else { break };
        let Some(schema) = doc.component(name) else { break };
        ty = Type::read(doc, schema);
    }
    ty
}
