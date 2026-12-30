//! `checks.ts`: the types of the answers as values, because those of the language are gone when
//! the program runs.

use std::collections::BTreeMap;

use abracadapi_spec::Field;

use crate::{
    layout::{fit, property, text},
    shape::Shape,
    text::{key, string},
};

/// By the name of the type.
#[derive(Default)]
pub struct Checks(BTreeMap<String, Check>);

enum Check {
    Alias(String),
    /// The fields, each with its type.
    Object(Vec<(String, String)>),
}

impl Checks {
    pub fn alias(&mut self, name: &str, shape: &Shape) {
        self.0.insert(name.to_owned(), Check::Alias(string(&shape.plain())));
    }

    pub fn object(&mut self, name: &str) {
        self.0.insert(name.to_owned(), Check::Object(Vec::new()));
    }

    pub fn field(&mut self, owner: &str, field: &Field, shape: &Shape) {
        // As a key of an object, both mean something else: these fields are not checked.
        if matches!(field.name.as_str(), "then" | "__proto__") {
            return;
        }
        let mark = if field.required { "" } else { "?" };
        let ty = string(&format!("{mark}{}", shape.plain()));
        if let Some(Check::Object(fields)) = self.0.get_mut(owner) {
            fields.push((key(&field.name), ty));
        }
    }

    pub fn write(&self) -> String {
        let all: String = self.0.iter().map(|(name, check)| check.write(name)).collect();
        let all = if all.is_empty() { all } else { format!("\n{all}") };
        format!(
            "/** What the API returns, to check it while the program runs. */\n\n\
             import type {{ Checks }} from \"./runtime/check.js\";\n\n\
             export const CHECKS: Checks = {{{all}}};\n"
        )
    }
}

impl Check {
    fn write(&self, name: &str) -> String {
        let fields = match self {
            Self::Alias(ty) => return property(name, ty.clone(), 1),
            Self::Object(fields) if fields.is_empty() => return property(name, "{}".to_owned(), 1),
            Self::Object(fields) => fields,
        };
        // After a long name, the object goes to the next line, one level in.
        let (gap, tabs) =
            if fit(&[text(format!("{name}: {{"))], 1) { (" ", 1) } else { ("\n\t\t", 2) };
        let lines = fields.iter().map(|(field, ty)| property(field, ty.clone(), tabs + 1));
        let lines: String = lines.collect();
        format!("\t{name}:{gap}{{\n{lines}{}}},\n", "\t".repeat(tabs))
    }
}
