//! The types of `models.ts` (what the API returns), `inputs.ts` (what it takes) and those
//! without a name in the document, which are written next to what uses them.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use abracadapi_plan::{Scope, pascal};
use abracadapi_spec::{Document, Field, Object, Type, summary};
use serde_json::Value;

use crate::{
    checks::Checks,
    layout::{render, text},
    shape::{ANY_NUMBER, ANY_TEXT, Shape},
    text::{comment, key, literal},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Open to values that the document does not list.
    Output,
    Input,
}

/// What the types of one place are written for, and what they need.
pub struct Place {
    pub side: Side,
    /// Whether it is a file of operations, which imports the definitions.
    pub is_outside: bool,
    /// The names of other files in use.
    pub uses: BTreeSet<&'static str>,
    /// Types without a name in the document, still to be written.
    extra: VecDeque<(String, Extra)>,
}

enum Extra {
    Object(Object),
    Alias(Shape),
}

pub struct Types<'a> {
    pub doc: &'a Document,
    /// The type of each definition, the same in both files.
    names: HashMap<&'a str, String>,
    outputs: Definitions,
    inputs: Definitions,
    /// What checks the answers, when it is asked for.
    pub checks: Option<Checks>,
}

/// Those of one file.
struct Definitions {
    scope: Scope,
    seen: HashSet<String>,
    pending: VecDeque<String>,
}

impl Place {
    pub fn new(side: Side, is_outside: bool) -> Self {
        Self { side, is_outside, uses: BTreeSet::new(), extra: VecDeque::new() }
    }
}

impl<'a> Types<'a> {
    /// `scope` has the names that the rest of the package uses.
    pub fn new(doc: &'a Document, mut scope: Scope) -> Self {
        let all = doc.root().pointer("/components/schemas").and_then(Value::as_object);
        let all = all.into_iter().flatten();
        let names = all.map(|(name, _)| (name.as_str(), scope.unique(&pascal(name)))).collect();
        let new = |scope| Definitions { scope, seen: HashSet::new(), pending: VecDeque::new() };
        Self { doc, names, outputs: new(scope.clone()), inputs: new(scope), checks: None }
    }

    fn side(&mut self, side: Side) -> &mut Definitions {
        match side {
            Side::Output => &mut self.outputs,
            Side::Input => &mut self.inputs,
        }
    }

    /// A new name. Those of the files of operations share a scope with the models,
    /// because the package exports both.
    pub fn unique(&mut self, name: &str, place: &Place) -> String {
        let side = if place.is_outside { Side::Output } else { place.side };
        self.side(side).scope.unique(&pascal(name))
    }

    /// The type as it is written in a place; `hint` names the types without a name.
    pub fn shape(&mut self, ty: &Type, hint: &str, place: &mut Place) -> Shape {
        let is_output = place.side == Side::Output;
        match ty {
            Type::Any => Shape::Word("unknown"),
            Type::Null => Shape::Word("null"),
            Type::Bool => Shape::Word("boolean"),
            Type::Int | Type::Float => Shape::Word("number"),
            Type::Bytes if !is_output => {
                place.uses.insert("Upload");
                Shape::Named("Upload".to_owned())
            }
            Type::Text | Type::DateTime | Type::Date | Type::Bytes => Shape::Word("string"),
            Type::Literal(values) => values_of(values, is_output),
            Type::List(item) => {
                Shape::List(Box::new(self.shape(item, &format!("{hint}Item"), place)))
            }
            Type::Map(item) => {
                place.uses.insert("Dict");
                Shape::Of("Dict", Box::new(self.shape(item, &format!("{hint}Value"), place)))
            }
            Type::Union(options) => self.union(options, hint, place),
            Type::Named(key) => self.definition(key, place),
            Type::Object(object) => self.extra(Extra::Object(object.clone()), hint, place),
        }
    }

    fn union(&mut self, options: &[Type], hint: &str, place: &mut Place) -> Shape {
        let mut parts = Vec::new();
        for (at, option) in options.iter().enumerate() {
            let hint = if at == 0 { hint.to_owned() } else { format!("{hint}{}", at + 1) };
            match self.shape(option, &hint, place) {
                Shape::Union(inner) => parts.extend(inner),
                part if options.len() > 1 && part.needs_name() => {
                    parts.push(self.extra(Extra::Alias(part), &hint, place));
                }
                part => parts.push(part),
            }
        }
        Shape::union(parts)
    }

    fn extra(&mut self, extra: Extra, hint: &str, place: &mut Place) -> Shape {
        let name = self.unique(hint, place);
        place.extra.push_back((name.clone(), extra));
        Shape::Named(name)
    }

    fn definition(&mut self, key: &str, place: &mut Place) -> Shape {
        let Some(name) = self.names.get(key).cloned() else { return Shape::Word("unknown") };
        let module = if place.side == Side::Output { "models" } else { "inputs" };
        let side = self.side(place.side);
        if side.seen.insert(key.to_owned()) {
            side.pending.push_back(key.to_owned());
        }
        if !place.is_outside {
            return Shape::Named(name);
        }
        place.uses.insert(module);
        Shape::Named(format!("{module}.{name}"))
    }

    /// The definitions in use, or nothing when there are none.
    pub fn file(&mut self, side: Side) -> Option<String> {
        let mut place = Place::new(side, false);
        let mut written = String::new();
        while let Some(key) = self.side(side).pending.pop_front() {
            let Some(schema) = self.doc.component(&key) else { continue };
            let ty = Type::read(self.doc, schema);
            let ty = if self.is_loop(&key, &ty, &mut HashSet::new()) { Type::Any } else { ty };
            let about = schema.get("description").and_then(Value::as_str).unwrap_or_default();
            let name = self.names.get(key.as_str()).cloned().unwrap_or_default();
            written.push('\n');
            written.push_str(&comment(&[summary(about, 300)], 0));
            let shape = match ty {
                Type::Object(object) => Extra::Object(object),
                ty => Extra::Alias(self.shape(&ty, &name, &mut place)),
            };
            written.push_str(&self.declare(&name, shape, &mut place));
            written.push_str(&self.extras(&mut place));
        }
        let about = match side {
            Side::Output => "/** What the API returns. */\n",
            Side::Input => "/** What the API takes. */\n",
        };
        let imports = types_import("./runtime/values.js", &place.uses, &["Dict", "Upload"]);
        let imports = if imports.is_empty() { imports } else { format!("\n{imports}") };
        (!written.is_empty()).then(|| format!("{about}{imports}{written}"))
    }

    /// The types without a name in the document that the place needs.
    pub fn extras(&mut self, place: &mut Place) -> String {
        let mut written = String::new();
        while let Some((name, extra)) = place.extra.pop_front() {
            written.push('\n');
            written.push_str(&self.declare(&name, extra, place));
        }
        written
    }

    fn declare(&mut self, name: &str, extra: Extra, place: &mut Place) -> String {
        match extra {
            Extra::Object(object) => self.interface(name, name, &object, place),
            Extra::Alias(shape) => {
                if let Some(checks) = self.checks_of(place) {
                    checks.alias(name, &shape);
                }
                shape.declare(name) + "\n"
            }
        }
    }

    /// `hint` starts the names of the types without one.
    pub fn interface(
        &mut self,
        name: &str,
        hint: &str,
        object: &Object,
        place: &mut Place,
    ) -> String {
        if let Some(checks) = self.checks_of(place) {
            checks.object(name);
        }
        let fields: String = object
            .fields
            .iter()
            .map(|field| {
                let hint = format!("{hint}{}", pascal(&field.name));
                self.field(name, field, &hint, place)
            })
            .collect();
        format!("export interface {name} {{\n{fields}}}\n")
    }

    /// Only what the API returns is checked.
    fn checks_of(&mut self, place: &Place) -> Option<&mut Checks> {
        self.checks.as_mut().filter(|_| place.side == Side::Output)
    }

    /// `owner` is the type that has the field.
    fn field(&mut self, owner: &str, field: &Field, hint: &str, place: &mut Place) -> String {
        let shape = self.shape(&field.ty, hint, place);
        if let Some(checks) = self.checks_of(place) {
            checks.field(owner, field, &shape);
        }
        let about = summary(&field.description, 200);
        let about = comment(&[about, format_of(&field.ty).to_owned()], 1);
        let mark = if field.required { ":" } else { "?:" };
        let start = vec![text(format!("{}{mark}", key(&field.name)))];
        let line = render(&[start, shape.after_colon(), vec![text(";")]].concat(), 1);
        format!("{about}{line}\n")
    }

    /// A definition that is only another name for itself, alone or among others.
    fn is_loop(&self, key: &str, ty: &Type, seen: &mut HashSet<String>) -> bool {
        match ty {
            Type::Named(next) if next == key => true,
            Type::Named(next) if seen.insert(next.clone()) => {
                let schema = self.doc.component(next);
                schema.is_some_and(|one| self.is_loop(key, &Type::read(self.doc, one), seen))
            }
            Type::Union(options) => options.iter().any(|one| self.is_loop(key, one, seen)),
            _ => false,
        }
    }
}

/// `import type { ... }` with the names of a file that are in use, or nothing.
pub fn types_import(file: &str, uses: &BTreeSet<&str>, names: &[&str]) -> String {
    let used: Vec<&str> = names.iter().copied().filter(|name| uses.contains(name)).collect();
    if used.is_empty() {
        return String::new();
    }
    format!("import type {{ {} }} from \"{file}\";\n", used.join(", "))
}

fn values_of(values: &[Value], is_open: bool) -> Shape {
    let mut parts: Vec<Shape> = values.iter().map(|value| Shape::Value(literal(value))).collect();
    if is_open && values.iter().any(Value::is_string) {
        parts.push(Shape::Word(ANY_TEXT));
    }
    if is_open && values.iter().any(Value::is_number) {
        parts.push(Shape::Word(ANY_NUMBER));
    }
    Shape::union(parts)
}

/// How a text with a date is written.
fn format_of(ty: &Type) -> &'static str {
    match ty {
        Type::DateTime => "Date and time, such as `2026-01-02T03:04:05Z`.",
        Type::Date => "Date, such as `2026-01-02`.",
        Type::List(item) => format_of(item),
        Type::Union(options) => options.first().map_or("", format_of),
        _ => "",
    }
}
