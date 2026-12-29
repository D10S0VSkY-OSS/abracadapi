//! Types with a list of values.

use serde_json::Value;

use super::{Kind, Types, Written, shape::is_text};
use crate::{
    names::{Scope, of_value},
    text::{Table, comment, string},
};

impl Types<'_> {
    pub(super) fn write_literal(&mut self, values: &[Value], hint: &str) -> Written {
        if values.iter().all(Value::is_boolean) {
            return Written::new("bool", Kind::Simple);
        }
        if !values.iter().all(is_text) && !values.iter().all(Value::is_i64) {
            return Written::new("any", Kind::Nilable);
        }
        // The same field, received and sent, has one type.
        let key = format!("{hint} {values:?}");
        if let Some(name) = self.shared.get(&key) {
            return Written::new(name, Kind::Simple);
        }
        let name = self.scope.unique(hint);
        self.shared.insert(key, name.clone());
        let place = super::Place { hint: name.clone(), side: super::Side::Output, owner: None };
        self.later(
            name.clone(),
            abracadapi_spec::Type::Literal(values.to_vec()),
            String::new(),
            place,
        );
        Written::new(name, Kind::Simple)
    }
}

pub fn write(name: &str, values: &[Value], about: &str, scope: &mut Scope) -> String {
    let base = if values.iter().all(is_text) { "string" } else { "int64" };
    let mut table = Table::default();
    for value in values {
        let (end, text) = match value.as_str() {
            Some(text) => (of_value(text), string(text)),
            None => (of_value(&value.to_string()), value.to_string()),
        };
        let constant = scope.unique(&format!("{name}{end}"));
        table.row("", vec![constant, name.to_owned(), format!("= {text}")]);
    }
    let usual = format!("{name} is one of the values below, or a newer one.");
    let about = comment(&[if about.is_empty() { usual } else { about.to_owned() }], "");
    format!(
        "{about}type {name} {base}\n\n// The values of {name} that the document mentions.\nconst (\n{})\n",
        table.finish()
    )
}
