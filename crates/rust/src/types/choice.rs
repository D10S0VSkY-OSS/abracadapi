//! A value that may be of several types: an `enum` with one variant for each.

use api2sdk_spec::Object;

use super::{Kind, Side, Spot, Types};
use crate::{
    layout,
    names::{Classes, UNLISTED, class},
    text::string,
};

struct Variant {
    name: String,
    ty: String,
    /// The fields with words that only this option has.
    words: Vec<(String, Vec<String>)>,
}

impl Types<'_> {
    pub(super) fn write_choice(&mut self, name: &str, options: Vec<Kind>, spot: Spot) -> String {
        let marks = self.marks(&options);
        let mut names = Classes::of_variants();
        let mut variants = Vec::new();
        for option in options {
            let label = names.unique(&label(&option));
            let words = self.words_of(&option, &marks);
            let is_struct = self.object_of(&option).is_some();
            // A definition with fields goes in a box: options of very different sizes
            // waste memory, and some contain themselves.
            let inside = Spot { by_value: false, ..spot };
            let ty = self.write_kind(option, &format!("{name}{label}"), inside);
            let ty = if is_struct { format!("Box<{ty}>") } else { ty };
            variants.push(Variant { name: label, ty, words });
        }
        for name in ["Serialize", "Value"] {
            self.mention(spot.file, name);
        }
        if spot.side == Side::Params {
            return definition(name, &variants, "Clone, Debug, Serialize");
        }
        self.mention(spot.file, "Deserialize");
        if marks.is_empty() {
            return definition(name, &variants, "Clone, Debug, PartialEq, Deserialize, Serialize");
        }
        for name in ["Deserializer", "http::agrees"] {
            self.mention(spot.file, name);
        }
        definition(name, &variants, "Clone, Debug, PartialEq, Serialize")
            + "\n"
            + &read_by_marks(name, &variants)
    }

    fn object_of(&mut self, option: &Kind) -> Option<Object> {
        match option {
            Kind::Struct(object) => Some(object.clone()),
            Kind::Named(name) => match &self.graph.definition(name).kind {
                Kind::Struct(object) => Some(object.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The fields that tell the options apart, such as `type`: every option with fields
    /// lists its words, and two options have either the same ones or none in common.
    fn marks(&mut self, options: &[Kind]) -> Vec<String> {
        let objects: Vec<Object> =
            options.iter().filter_map(|option| self.object_of(option)).collect();
        let Some(first) = objects.first() else { return Vec::new() };
        let tells = |name: &&String| {
            let words = objects.iter().map(|object| self.words_in(object, name));
            words.collect::<Option<Vec<_>>>().is_some_and(|words| are_apart(&words))
        };
        first.fields.iter().map(|field| &field.name).filter(tells).cloned().collect()
    }

    fn words_in(&self, object: &Object, name: &str) -> Option<Vec<String>> {
        let field = object.fields.iter().find(|field| field.name == name)?;
        self.graph.words_of(&field.ty)
    }

    fn words_of(&mut self, option: &Kind, marks: &[String]) -> Vec<(String, Vec<String>)> {
        let Some(object) = self.object_of(option) else { return Vec::new() };
        let words = |name: &String| Some((name.clone(), self.words_in(&object, name)?));
        marks.iter().filter_map(words).collect()
    }
}

/// Whether some of these lists are different, and those have nothing in common.
fn are_apart(all: &[Vec<String>]) -> bool {
    let mut pairs = all.iter().enumerate().flat_map(|(at, one)| {
        all.iter().skip(at + 1).filter(move |other| *other != one).map(move |other| (one, other))
    });
    let mut are_different = false;
    pairs.all(|(one, other)| {
        are_different = true;
        !one.iter().any(|word| other.contains(word))
    }) && are_different
}

fn label(option: &Kind) -> String {
    let label = match option {
        Kind::Any => "Any",
        Kind::Bool => "Bool",
        Kind::Int => "Int",
        Kind::Float => "Float",
        Kind::Text => "Text",
        Kind::Words(_) => "Word",
        Kind::List(_) => "List",
        Kind::Map(_) => "Map",
        Kind::Struct(_) | Kind::Choice(_) => "Object",
        Kind::Named(name) => return class(name),
    };
    label.to_owned()
}

fn definition(name: &str, variants: &[Variant], derives: &str) -> String {
    let variants: String =
        variants.iter().map(|one| layout::variant(4, &one.name, &one.ty)).collect();
    format!(
        "#[derive({derives})]\n#[serde(untagged)]\npub enum {name} {{\n{variants}    \
         /// A value that the document does not list.\n    {UNLISTED}(Value),\n}}\n"
    )
}

/// Reads the option that the words of the value announce. Without them, one with few
/// required fields would take the values of the rest.
fn read_by_marks(name: &str, variants: &[Variant]) -> String {
    let tries: String = variants.iter().map(try_variant).collect();
    format!(
        "impl<'de> Deserialize<'de> for {name} {{\n    \
         fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {{\n        \
         let value = Value::deserialize(deserializer)?;\n{tries}        \
         Ok(Self::{UNLISTED}(value))\n    }}\n}}\n"
    )
}

fn try_variant(variant: &Variant) -> String {
    let calls: Vec<Vec<String>> = variant
        .words
        .iter()
        .map(|(field, words)| {
            let words = words.iter().map(|word| string(word)).collect::<Vec<_>>().join(", ");
            vec!["&value".to_owned(), string(field), format!("&[{words}]")]
        })
        .collect();
    let mut out = String::new();
    let mut conditions = Vec::new();
    for (at, arguments) in calls.iter().enumerate() {
        let line = layout::call(0, "agrees", arguments, "");
        if line.lines().count() == 1 {
            conditions.push(line.trim_end().to_owned());
            continue;
        }
        // Many words do not fit in a condition.
        let name = format!("mark_{}", at + 1);
        out.push_str(&layout::call(8, &format!("let {name} = agrees"), arguments, ";"));
        conditions.push(name);
    }
    conditions.push("let Ok(one) = Deserialize::deserialize(&value)".to_owned());
    let end = match conditions.as_slice() {
        [_] => " ",
        // Only a name may share its line with a `let`.
        [first, _] if first.starts_with("mark_") => " ",
        _ => "\n        ",
    };
    let glue = if end == " " { " && " } else { "\n            && " };
    let conditions = conditions.join(glue);
    let result = layout::nested(12, "return Ok", &format!("Self::{}", variant.name), "one", ";");
    out + &format!("        if {conditions}{end}{{\n{result}        }}\n")
}
