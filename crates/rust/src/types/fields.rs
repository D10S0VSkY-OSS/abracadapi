//! The structs, with their fields.

use abracadapi_plan::snake;
use abracadapi_spec::{Object, Type, summary};

use super::{Hint, Side, Spot, Types};
use crate::{
    docs::{code, docs},
    layout,
    names::{self, UNLISTED, class},
    text::string,
};

/// The longest description of a field.
const ABOUT: usize = 200;
/// The most arguments that a function has: more are hard to tell apart.
const MANY: usize = 7;

/// The files that a value takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Uploads {
    None,
    One,
    Many,
}

pub struct Field {
    /// In Rust.
    pub name: String,
    /// In the request or in the answer.
    pub wire: String,
    /// Without the `Option`.
    pub ty: String,
    pub nullable: bool,
    pub required: bool,
    pub about: String,
    /// The only text that it takes.
    pub constant: Option<String>,
    /// Whether it is written as one more field of the JSON.
    pub is_inside: bool,
}

impl Field {
    /// The type of a value that comes from the API: what is missing is `None`.
    fn read_type(&self) -> String {
        if self.nullable || !self.required {
            format!("Option<{}>", self.ty)
        } else {
            self.ty.clone()
        }
    }

    /// The type of a value that goes to the API, where nothing and `null` are not the same.
    fn sent_type(&self) -> String {
        let ty = if self.nullable { format!("Option<{}>", self.ty) } else { self.ty.clone() };
        if self.required { ty } else { format!("Option<{ty}>") }
    }

    /// Whether `new` asks for it.
    fn is_asked(&self) -> bool {
        self.required && self.constant.is_none()
    }

    fn declaration(&self, attributes: &str, ty: &str) -> String {
        let about = docs(std::slice::from_ref(&self.about), 4);
        about + attributes + &layout::field(4, &format!("pub {}", self.name), ty)
    }

    fn rename(&self) -> String {
        if self.name == self.wire { String::new() } else { rename(4, &self.wire) }
    }
}

/// `#[serde(rename = "...")]`
pub fn rename(indent: usize, wire: &str) -> String {
    layout::attribute(indent, "serde", &format!("rename = {}", string(wire)))
}

impl Types<'_> {
    pub(super) fn fields(&mut self, class_name: &str, object: &Object, spot: Spot) -> Vec<Field> {
        let mut scope = names::of_struct();
        let mut fields = Vec::new();
        for field in &object.fields {
            let hint = Hint { parent: class_name, field: &class(&field.name) };
            let written = self.write(&field.ty, hint, spot);
            fields.push(Field {
                name: scope.unique(&snake(&field.name)),
                wire: field.name.clone(),
                ty: written.text,
                nullable: written.nullable,
                required: field.required,
                about: self.about(&field.description, &field.ty),
                constant: self.constant(&field.ty),
                is_inside: true,
            });
        }
        fields
    }

    pub fn constant(&self, ty: &Type) -> Option<String> {
        self.graph.constant(ty)
    }

    /// The description of a value, and what its type does not say.
    pub fn about(&self, text: &str, ty: &Type) -> String {
        let text = summary(text, ABOUT);
        let note = match ty {
            Type::DateTime => "A date and time, such as `2026-01-02T03:04:05Z`.".to_owned(),
            Type::Date => "A date, such as `2026-01-02`.".to_owned(),
            Type::Literal(all) if all.iter().all(|one| one.is_i64()) => {
                let all: Vec<String> = all.iter().map(|one| code(&one.to_string())).collect();
                format!("One of {}.", all.join(", "))
            }
            ty => match self.constant(ty) {
                Some(only) => format!("Always {}.", code(&only)),
                None => String::new(),
            },
        };
        match (text.is_empty(), note.is_empty()) {
            (_, true) => text,
            (true, _) => note,
            _ => format!("{}. {note}", text.trim_end_matches('.')),
        }
    }

    /// Adds a struct with these fields to `params.rs`. `is_sent` says whether it is
    /// also written as JSON.
    pub fn add_struct(&mut self, class: &str, fields: &[Field], is_sent: bool) {
        let is_big = fields.iter().filter(|field| field.is_asked()).count() > MANY;
        // Too many for the arguments of `new`: they get a struct of their own.
        let required = match is_big {
            true => self.name(Side::Params, &format!("{class}Required")),
            false => String::new(),
        };
        if is_sent {
            self.mention(Some(Side::Params), "Serialize");
        }
        self.add(Side::Params, &write_params(class, fields, is_sent, &required));
    }

    /// Whether a value of a multipart body is a file.
    pub fn uploads(&self, ty: &Type) -> Uploads {
        self.uploads_inside(ty, 0)
    }

    fn uploads_inside(&self, ty: &Type, depth: usize) -> Uploads {
        match ty {
            Type::Bytes => Uploads::One,
            Type::List(item) if self.uploads_inside(item, depth + 1) != Uploads::None => {
                Uploads::Many
            }
            Type::Union(all) => {
                let all = all.iter().map(|one| self.uploads_inside(one, depth + 1));
                all.max().unwrap_or(Uploads::None)
            }
            // A definition may be only a name for itself.
            Type::Named(name) if depth < 32 => match self.doc().component(name) {
                Some(schema) => self.uploads_inside(&Type::read(self.doc(), schema), depth + 1),
                None => Uploads::None,
            },
            _ => Uploads::None,
        }
    }
}

/// What the API returns.
pub fn write_model(class: &str, fields: &[Field]) -> String {
    let write = |field: &Field| field.declaration(&field.rename(), &field.read_type());
    let fields: String = fields.iter().map(write).collect();
    format!(
        "#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]\npub struct {class} {{\n{fields}    \
         /// The fields that the document does not list.\n    #[serde(flatten)]\n    \
         pub extra: Map<String, Value>,\n}}\n"
    )
}

/// What the API takes. `required` names the struct of those that `new` asks for, if
/// they are many.
fn write_params(class: &str, fields: &[Field], is_sent: bool, required: &str) -> String {
    let is_simple = fields.iter().all(|field| !field.required);
    let mut derives = vec!["Clone", "Debug"];
    derives.extend(is_simple.then_some("Default"));
    derives.extend(is_sent.then_some("Serialize"));
    let written: String = fields.iter().map(|field| field.sent(is_sent)).collect();
    let mut out =
        format!("#[derive({})]\npub struct {class} {{\n{written}}}\n", derives.join(", "));
    if !is_simple {
        out.push('\n');
        out.push_str(&write_new(class, fields, required));
    }
    out
}

impl Field {
    fn sent(&self, is_sent: bool) -> String {
        let attributes = match (is_sent, self.is_inside) {
            (false, _) => String::new(),
            (true, false) => "    #[serde(skip)]\n".to_owned(),
            (true, true) if self.required => self.rename(),
            (true, true) => {
                self.rename() + "    #[serde(skip_serializing_if = \"Option::is_none\")]\n"
            }
        };
        self.declaration(&attributes, &self.sent_type())
    }

    /// The value that a new struct has.
    fn initial(&self, required: &str) -> String {
        let name = &self.name;
        match &self.constant {
            _ if !self.required => format!("{name}: None"),
            Some(only) if self.nullable => format!("{name}: Some({}.to_owned())", string(only)),
            Some(only) => format!("{name}: {}.to_owned()", string(only)),
            None if !required.is_empty() => format!("{name}: required.{name}"),
            None if self.is_text() => format!("{name}: {name}.into()"),
            None => name.clone(),
        }
    }

    fn is_text(&self) -> bool {
        self.ty == "String" && !self.nullable
    }

    fn argument(&self) -> String {
        let ty = if self.is_text() { "impl Into<String>".to_owned() } else { self.sent_type() };
        format!("{}: {ty}", self.name)
    }
}

/// `new` with the required fields, or `Default` when they have only one value.
fn write_new(class: &str, fields: &[Field], required: &str) -> String {
    let asked: Vec<&Field> = fields.iter().filter(|field| field.is_asked()).collect();
    let values: Vec<String> = fields.iter().map(|field| field.initial(required)).collect();
    let body = layout::literal(8, "Self", &values);
    if asked.is_empty() {
        return format!(
            "impl Default for {class} {{\n    fn default() -> Self {{\n{body}    }}\n}}\n"
        );
    }
    let mut arguments: Vec<String> = asked.iter().map(|field| field.argument()).collect();
    let mut out = String::new();
    if !required.is_empty() {
        arguments = vec![format!("required: {required}")];
        let write = |field: &&Field| field.declaration("", &field.sent_type());
        let fields: String = asked.iter().map(write).collect();
        out = format!(
            "/// The required fields of [`{class}`].\n#[derive(Clone, Debug)]\n\
             pub struct {required} {{\n{fields}}}\n\n"
        );
    }
    let head = layout::signature(4, "pub fn new", &arguments, " -> Self {");
    let about =
        if values.len() > asked.len() { "    /// With the required fields only.\n" } else { "" };
    out + &format!("impl {class} {{\n{about}{head}{body}    }}\n}}\n")
}

/// An `enum` with the words that the document lists, and any other.
pub fn write_words(class_name: &str, words: &[String]) -> String {
    let mut variants = names::Classes::of_variants();
    let variant = |word: &String| {
        let name = if word.is_empty() { "Empty".to_owned() } else { class(word) };
        let name = variants.unique(&name);
        let rename = if name == *word { String::new() } else { rename(4, word) };
        format!("{rename}    {name},\n")
    };
    let variants: String = words.iter().map(variant).collect();
    format!(
        "#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]\n\
         pub enum {class_name} {{\n{variants}    /// A value that the document does not list.\n    \
         #[serde(untagged)]\n    {UNLISTED}(String),\n}}\n"
    )
}
