//! The classes of `models.py` (what the API returns) and `params.py` (what it takes).

mod write;

use std::collections::{BTreeSet, HashMap, VecDeque};

use api2sdk_spec::{Document, Object, Type, summary};

use crate::{
    names::{Scope, pascal},
    text::literal,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Pydantic models, open to values that the document does not list.
    Output,
    /// Typed dictionaries.
    Input,
}

pub struct Classes<'a> {
    doc: &'a Document,
    side: Side,
    scope: Scope,
    /// The class of each definition of the document.
    named: HashMap<String, String>,
    /// Classes with a name that are still to be written.
    pending: VecDeque<(String, Type, String)>,
    imports: BTreeSet<&'static str>,
}

impl<'a> Classes<'a> {
    pub fn new(doc: &'a Document, side: Side) -> Self {
        Self {
            doc,
            side,
            scope: Scope::of_classes(),
            named: HashMap::new(),
            pending: VecDeque::new(),
            imports: BTreeSet::new(),
        }
    }

    pub fn read(&self, schema: &serde_json::Value) -> Type {
        Type::read(self.doc, schema)
    }

    /// The type as written in `resources/*.py`, and what that file has to import;
    /// `hint` names classes without a name.
    pub fn outside(&mut self, ty: &Type, hint: &str) -> (String, BTreeSet<&'static str>) {
        let module = match self.side {
            Side::Output => "models.",
            Side::Input => "params.",
        };
        let own = std::mem::take(&mut self.imports);
        let written = self.write(ty, hint, module);
        (written, std::mem::replace(&mut self.imports, own))
    }

    fn write(&mut self, ty: &Type, hint: &str, module: &str) -> String {
        let is_output = self.side == Side::Output;
        match ty {
            Type::Any => self.import("Any"),
            Type::Null => "None".to_owned(),
            Type::Bool => "bool".to_owned(),
            Type::Int => "int".to_owned(),
            Type::Float => "float".to_owned(),
            Type::Text => "str".to_owned(),
            Type::Bytes if is_output => "str".to_owned(),
            Type::Bytes => self.import("Upload"),
            Type::DateTime if is_output => self.import("_dt.datetime"),
            Type::Date if is_output => self.import("_dt.date"),
            Type::DateTime | Type::Date | Type::Literal(_) => {
                self.write_options(ty, hint, module).join(" | ")
            }
            Type::List(item) => {
                let item = self.write(item, &format!("{hint}Item"), module);
                // A group usually has a method called `list`, which hides the type.
                let list = match (is_output, module.is_empty()) {
                    (true, true) => "list".to_owned(),
                    (true, false) => self.import("builtins.list"),
                    _ => self.import("Sequence"),
                };
                format!("{list}[{item}]")
            }
            Type::Map(item) => {
                let item = self.write(item, &format!("{hint}Value"), module);
                let map = if is_output { "dict".to_owned() } else { self.import("Mapping") };
                format!("{map}[str, {item}]")
            }
            Type::Union(options) => {
                let mut written: Vec<String> = Vec::new();
                for (at, option) in options.iter().enumerate() {
                    let hint = if at == 0 { hint.to_owned() } else { format!("{hint}{}", at + 1) };
                    for one in self.write_options(option, &hint, module) {
                        if !written.contains(&one) {
                            written.push(one);
                        }
                    }
                }
                written.join(" | ")
            }
            Type::Named(name) => format!("{module}{}", self.class_of(name)),
            Type::Object(_) => {
                let class = self.scope.unique(&pascal(hint));
                self.pending.push_back((class.clone(), ty.clone(), String::new()));
                format!("{module}{class}")
            }
        }
    }

    fn import(&mut self, name: &'static str) -> String {
        self.imports.insert(name);
        name.to_owned()
    }

    /// The types that one takes: a date can be given as text, and the values that the
    /// API returns may grow.
    fn write_options(&mut self, ty: &Type, hint: &str, module: &str) -> Vec<String> {
        let is_output = self.side == Side::Output;
        let text = "str".to_owned();
        match ty {
            Type::DateTime if !is_output => vec![self.import("_dt.datetime"), text],
            Type::Date if !is_output => vec![self.import("_dt.date"), text],
            Type::Literal(values) => {
                let all = values.iter().map(literal).collect::<Vec<_>>().join(", ");
                let mut options = vec![format!("{}[{all}]", self.import("Literal"))];
                if is_output && values.iter().any(serde_json::Value::is_string) {
                    options.push(text);
                }
                if is_output && values.iter().any(serde_json::Value::is_i64) {
                    options.push("int".to_owned());
                }
                options
            }
            _ => vec![self.write(ty, hint, module)],
        }
    }

    fn class_of(&mut self, name: &str) -> String {
        if let Some(class) = self.named.get(name) {
            return class.clone();
        }
        let class = self.scope.unique(&pascal(name));
        self.named.insert(name.to_owned(), class.clone());
        let (ty, about) = match self.doc.component(name) {
            Some(schema) => {
                let about = schema.get("description").and_then(|text| text.as_str());
                (Type::read(self.doc, schema), summary(about.unwrap_or_default(), 300))
            }
            None => (Type::Any, String::new()),
        };
        let ty = if self.is_loop(name, &ty) { Type::Any } else { ty };
        self.pending.push_back((class.clone(), ty, about));
        class
    }

    /// A definition that is only another name for itself.
    fn is_loop(&self, name: &str, ty: &Type) -> bool {
        let mut target = ty.clone();
        for _ in 0..32 {
            let Type::Named(next) = &target else { return false };
            if next == name {
                return true;
            }
            let Some(schema) = self.doc.component(next) else { return false };
            target = Type::read(self.doc, schema);
        }
        true
    }

    /// The fields of a body whose values can be written as arguments.
    pub fn fields_of(&self, ty: &Type) -> Option<Object> {
        match ty {
            Type::Object(object) => Some(object.clone()),
            Type::Named(name) => {
                let ty = Type::read(self.doc, self.doc.component(name)?);
                if let Type::Object(object) = ty { Some(object) } else { None }
            }
            _ => None,
        }
    }
}
