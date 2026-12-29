//! Values of several types: Go has no unions, so these keep the value and give it as each
//! of its options.

use abracadapi_spec::Type;
use serde_json::Value;

use super::{Kind, Place, Side, Types, Written};
use crate::{
    names::Scope,
    text::{comment, string},
};

impl Types<'_> {
    pub(super) fn write_union(&mut self, options: &[Type], place: &Place) -> Written {
        let (ty, is_null) = self.simplify(Type::Union(options.to_vec()));
        let mut written = match &ty {
            Type::Union(options) if options.iter().all(is_basic) => {
                Written::new(self.basic_union(options, place.side), Kind::Struct)
            }
            Type::Union(_) => {
                let name = self.scope.unique(&place.name());
                self.later(name.clone(), ty, String::new(), place.clone());
                Written::new(name, Kind::Struct)
            }
            one => self.write(one, place),
        };
        written.is_null |= is_null;
        written
    }

    /// `StringOrInt` is one type for every place that takes both.
    fn basic_union(&mut self, options: &[Type], side: Side) -> String {
        let place = Place { hint: String::new(), side, owner: None };
        let mut labels: Vec<String> =
            options.iter().map(|option| label(&self.write(option, &place).text)).collect();
        labels.sort();
        let place = Place { hint: labels.join("Or"), ..place };
        let key = format!("{} {side:?}", place.hint);
        if let Some(name) = self.shared.get(&key) {
            return name.clone();
        }
        let name = self.scope.unique(&place.name());
        self.shared.insert(key, name.clone());
        self.later(name.clone(), Type::Union(options.to_vec()), String::new(), place);
        name
    }

    pub(super) fn union(
        &mut self,
        name: &str,
        options: &[Type],
        about: &str,
        place: &Place,
    ) -> String {
        let mut scope = Scope::new(&["Raw", "MarshalJSON", "UnmarshalJSON"]);
        let mut labels = Vec::new();
        let mut code = String::new();
        for (at, option) in options.iter().enumerate() {
            let end = if at == 0 { String::new() } else { format!("{}", at + 1) };
            let written = self.write(option, &place.inside(&format!("Option{end}")));
            let label = scope.unique(&label(&written.text));
            code.push_str(&match place.side {
                Side::Output => self.reader(name, &label, &written, option),
                Side::Input => self.builder(name, &place.hint, &label, &written),
            });
            labels.push(label);
        }
        let base = match place.side {
            Side::Output => {
                self.files.extend(["union.go", "fields.go"]);
                "union"
            }
            Side::Input => {
                self.files.insert("choice.go");
                "choice"
            }
        };
        let list = format!("{name} is one of these: {}.", labels.join(", "));
        let about = comment(&[about.to_owned(), list], "");
        format!("{about}type {name} struct{{ {base} }}\n{code}")
    }

    fn reader(&mut self, name: &str, label: &str, written: &Written, option: &Type) -> String {
        let ty = written.reply();
        let marks: String = self
            .marks(option)
            .iter()
            .map(|(field, value)| format!(", pair{{{}, {}}}", string(field), string(value)))
            .collect();
        format!(
            "\n// As{label} reads it as this option, and fails when it is another one.\n\
             func (v {name}) As{label}() ({ty}, error) {{\n\t\
             return readOption[{ty}](v.union{marks})\n}}\n"
        )
    }

    fn builder(&mut self, name: &str, hint: &str, label: &str, written: &Written) -> String {
        let function = self.scope.unique(&format!("{hint}From{label}"));
        format!(
            "\n// {function} chooses this option.\n\
             func {function}(value {}) {name} {{\n\treturn {name}{{choice{{value}}}}\n}}\n",
            written.plain()
        )
    }

    /// The required fields of an object that can only have one value.
    fn marks(&mut self, option: &Type) -> Vec<(String, String)> {
        let ty = match option {
            Type::Named(name) => self.shape(name).ty.clone(),
            other => other.clone(),
        };
        let Type::Object(object) = ty else { return Vec::new() };
        let mut marks = Vec::new();
        for field in object.fields.into_iter().filter(|field| field.required) {
            if let (Type::Literal(values), _) = self.simplify(field.ty) {
                let only =
                    if let [Value::String(only)] = values.as_slice() { Some(only) } else { None };
                marks.extend(only.map(|only| (field.name, only.clone())));
            }
        }
        marks
    }
}

fn is_basic(ty: &Type) -> bool {
    matches!(ty, Type::Text | Type::Int | Type::Float | Type::Bool)
}

/// `[]string` gives `StringList`.
fn label(ty: &str) -> String {
    let ty = ty.trim_start_matches('*');
    if let Some(item) = ty.strip_prefix("[]") {
        return format!("{}List", label(item));
    }
    if let Some(item) = ty.strip_prefix("map[string]") {
        return format!("{}Map", label(item));
    }
    match ty {
        "string" => "String",
        "int64" => "Int",
        "float64" => "Float",
        "bool" => "Bool",
        "time.Time" => "Time",
        "any" => "Any",
        name => name.strip_suffix("Param").filter(|name| !name.is_empty()).unwrap_or(name),
    }
    .to_owned()
}
