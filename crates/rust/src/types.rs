//! The types of `models.rs` (what the API returns, and the lists of words) and of
//! `params.rs` (what it takes).

mod choice;
mod fields;
mod graph;

use std::collections::{BTreeSet, HashMap, VecDeque};

use api2sdk_spec::{Document, Type, summary};

pub use fields::{Field, Uploads};
use graph::{Graph, Kind};

use crate::{
    docs::docs,
    layout,
    names::{Classes, UNLISTED, class},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Models,
    Params,
}

/// Where a type is mentioned.
#[derive(Clone, Copy)]
pub struct Spot<'s> {
    /// The file. Another one writes `models::` or `params::`.
    pub file: Option<Side>,
    /// Whether the value comes from the API or goes to it.
    pub side: Side,
    /// The definition whose fields are being written.
    pub owner: Option<&'s str>,
    /// Whether the value is right there, and not inside a list.
    pub by_value: bool,
}

/// A type as text, without its `null`.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub text: String,
    pub nullable: bool,
}

impl Written {
    /// With the `Option` of the `null`.
    pub fn whole(self) -> String {
        if self.nullable { format!("Option<{}>", self.text) } else { self.text }
    }
}

pub struct Types<'a> {
    graph: Graph<'a>,
    models: Module,
    params: Module,
    /// What the file of a group has to import for the types that it mentions.
    pub outside: BTreeSet<&'static str>,
}

struct Module {
    classes: Classes,
    /// The type of each definition of the document.
    named: HashMap<String, String>,
    pending: VecDeque<Pending>,
    text: String,
    /// What it has to import.
    uses: BTreeSet<&'static str>,
}

/// A type with a name that is still to be written.
struct Pending {
    class: String,
    kind: Kind,
    about: String,
    owner: Option<String>,
}

impl<'a> Types<'a> {
    pub fn new(doc: &'a Document) -> Self {
        let new = || Module {
            classes: Classes::of_types(),
            named: HashMap::new(),
            pending: VecDeque::new(),
            text: String::new(),
            uses: BTreeSet::new(),
        };
        let (models, params) = (new(), new());
        Self { graph: Graph::new(doc), models, params, outside: BTreeSet::new() }
    }

    pub fn doc(&self) -> &'a Document {
        self.graph.doc
    }

    fn module(&mut self, side: Side) -> &mut Module {
        match side {
            Side::Models => &mut self.models,
            Side::Params => &mut self.params,
        }
    }

    /// Notes that a file mentions one of the names that it has to import.
    pub fn mention(&mut self, file: Option<Side>, name: &'static str) {
        match file {
            Some(side) => self.module(side).uses.insert(name),
            None => self.outside.insert(name),
        };
    }

    /// A name that no other type of the file has.
    pub fn name(&mut self, side: Side, hint: &str) -> String {
        self.module(side).classes.unique(hint)
    }

    /// Adds a type that is written elsewhere.
    pub fn add(&mut self, side: Side, text: &str) {
        self.module(side).text.push_str(text);
    }

    /// The type as written in a file; `hint` names those without a name.
    pub fn write(&mut self, ty: &Type, hint: &str, spot: Spot) -> Written {
        let shape = self.graph.shape(ty);
        Written { text: self.write_kind(shape.kind, hint, spot), nullable: shape.nullable }
    }

    fn write_kind(&mut self, kind: Kind, hint: &str, spot: Spot) -> String {
        let inside = Spot { by_value: false, ..spot };
        match kind {
            Kind::Any => {
                self.mention(spot.file, "Value");
                "Value".to_owned()
            }
            Kind::Bool => "bool".to_owned(),
            Kind::Int => "i64".to_owned(),
            Kind::Float => "f64".to_owned(),
            Kind::Text => "String".to_owned(),
            Kind::List(item) => {
                format!("Vec<{}>", self.write(&item, &format!("{hint}Item"), inside).whole())
            }
            Kind::Map(item) => {
                self.mention(spot.file, "BTreeMap");
                let item = self.write(&item, &format!("{hint}Value"), inside).whole();
                format!("BTreeMap<String, {item}>")
            }
            Kind::Named(name) => self.write_named(&name, spot),
            kind => {
                let class = self.name(spot.side, hint);
                let owner = spot.owner.map(str::to_owned);
                let new = Pending { class: class.clone(), kind, about: String::new(), owner };
                self.module(spot.side).pending.push_back(new);
                self.prefixed(class, spot.side, spot.file)
            }
        }
    }

    fn write_named(&mut self, name: &str, spot: Spot) -> String {
        let shape = self.graph.definition(name);
        // The lists of words are the same on both sides, so there is only one of each.
        let side = if matches!(shape.kind, Kind::Words(_)) { Side::Models } else { spot.side };
        let class = match self.module(side).named.get(name) {
            Some(class) => class.clone(),
            None => self.define(name, side, shape.kind.clone()),
        };
        let class = self.prefixed(class, side, spot.file);
        let is_cycle = spot.by_value
            && matches!(shape.kind, Kind::Struct(_))
            && spot.owner.is_some_and(|owner| self.graph.is_cycle(owner, name));
        if is_cycle { format!("Box<{class}>") } else { class }
    }

    fn prefixed(&mut self, class: String, side: Side, file: Option<Side>) -> String {
        if file == Some(side) {
            return class;
        }
        let module = if side == Side::Models { "models" } else { "params" };
        self.mention(file, module);
        format!("{module}::{class}")
    }

    fn define(&mut self, name: &str, side: Side, kind: Kind) -> String {
        let schema = self.doc().component(name);
        let about = schema.and_then(|schema| schema.get("description")?.as_str());
        let about = summary(about.unwrap_or_default(), 300);
        let class = self.name(side, &class(name));
        let new = Pending { class: class.clone(), kind, about, owner: Some(name.to_owned()) };
        let module = self.module(side);
        module.named.insert(name.to_owned(), class.clone());
        module.pending.push_back(new);
        class
    }

    /// The two files, once every operation is written.
    pub fn finish(mut self) -> [(&'static str, String); 2] {
        // Those of `params` first, because they mention some of `models`.
        for side in [Side::Params, Side::Models] {
            while let Some(next) = self.module(side).pending.pop_front() {
                self.write_definition(&next, side);
            }
        }
        [
            ("models.rs", file("What the API returns.", &self.models)),
            ("params.rs", file("What the API takes.", &self.params)),
        ]
    }

    fn write_definition(&mut self, new: &Pending, side: Side) {
        let spot = Spot { file: Some(side), side, owner: new.owner.as_deref(), by_value: true };
        let about = docs(std::slice::from_ref(&new.about), 0);
        let class = new.class.as_str();
        self.add(side, &format!("\n{about}"));
        let text = match new.kind.clone() {
            Kind::Words(words) => {
                self.mention(Some(side), "Deserialize");
                self.mention(Some(side), "Serialize");
                write_words(class, &words)
            }
            Kind::Struct(object) => {
                let fields = self.fields(class, &object, spot);
                if side == Side::Params {
                    return self.add_struct(class, &fields, true);
                }
                for name in ["Deserialize", "Map", "Serialize", "Value"] {
                    self.mention(spot.file, name);
                }
                fields::write_model(class, &fields)
            }
            Kind::Choice(options) => self.write_choice(class, options, spot),
            other => {
                let target = self.write_kind(other, class, spot);
                format!("pub type {class} = {target};\n")
            }
        };
        self.add(side, &text);
    }
}

fn file(about: &str, module: &Module) -> String {
    let uses = imports(&module.uses);
    let gap = if uses.is_empty() { "" } else { "\n" };
    format!("//! {about}\n{gap}{uses}{}", module.text)
}

/// The `use` lines for these names.
pub fn imports(uses: &BTreeSet<&'static str>) -> String {
    let pick = |module: &str, names: &[&'static str]| {
        let used: Vec<_> = names.iter().copied().filter(|name| uses.contains(name)).collect();
        layout::import(module, &used)
    };
    let own = ["Events", "File", "Page", "Result", "http::agrees", "models", "params"];
    let groups = [
        pick("std::collections", &["BTreeMap"]),
        pick("serde", &["Deserialize", "Deserializer", "Serialize"])
            + &pick("serde_json", &["Map", "Value"]),
        pick("crate", &own),
        pick("crate::http", &["Call", "Form", "Http", "Method", "Style", "segment"]),
    ];
    let [standard, others, own, http] = groups;
    // One alone that is a type goes before the modules.
    let is_first = own.lines().all(|line| !line.contains('{') && !line.contains("::m"));
    let own = if is_first { own + &http } else { http + &own };
    let groups = [standard, others, own];
    groups.into_iter().filter(|group| !group.is_empty()).collect::<Vec<_>>().join("\n")
}

/// An `enum` with the words that the document lists, and any other.
fn write_words(class_name: &str, words: &[String]) -> String {
    let mut variants = Classes::of_variants();
    let variant = |word: &String| {
        let name = if word.is_empty() { "Empty".to_owned() } else { class(word) };
        let name = variants.unique(&name);
        let rename = if name == *word { String::new() } else { fields::rename(4, word) };
        format!("{rename}    {name},\n")
    };
    let variants: String = words.iter().map(variant).collect();
    format!(
        "#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]\n\
         pub enum {class_name} {{\n{variants}    /// A value that the document does not list.\n    \
         #[serde(untagged)]\n    {UNLISTED}(String),\n}}\n"
    )
}
