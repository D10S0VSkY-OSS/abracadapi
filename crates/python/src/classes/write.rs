//! The text of the classes.

use abracadapi_plan::{pascal, snake};
use abracadapi_spec::{Field, Object, Type};

use super::{Classes, Side};
use crate::{
    imports::imports,
    names::{self, is_name},
    text::{docstring, string},
};

const MODEL: &str = "

class Model(BaseModel):
    \"\"\"Keeps the fields that the document does not mention.\"\"\"

    model_config = ConfigDict(
        extra=\"allow\", populate_by_name=True, protected_namespaces=(), defer_build=True
    )
";

impl Classes<'_> {
    /// The whole file.
    pub fn finish(mut self) -> String {
        let mut written = String::new();
        while let Some((class, ty, about)) = self.pending.pop_front() {
            written.push_str("\n\n");
            match (&ty, self.side) {
                (Type::Object(object), Side::Output) => {
                    written.push_str(&self.write_model(&class, object, &about));
                }
                (Type::Object(object), Side::Input) => {
                    written.push_str(&self.write_dict(&class, object, &about));
                }
                _ => {
                    let target = self.write(&ty, &class, "");
                    written.push_str(&format!("type {class} = {target}\n"));
                }
            }
        }
        let (about, base) = match self.side {
            Side::Output => ("What the API returns.", MODEL),
            Side::Input => ("What the API takes.", ""),
        };
        let head = imports(&self.imports, self.side);
        // Classes go two lines after the imports, and anything else one.
        if base.is_empty() && written.len() > 2 && !written.starts_with("\n\nclass") {
            written = written.split_off(if head.is_empty() { 2 } else { 1 });
        }
        format!(
            "\"\"\"{about}\"\"\"\n\nfrom __future__ import annotations\n\n{head}{base}{written}"
        )
    }

    fn write_model(&mut self, class: &str, object: &Object, about: &str) -> String {
        let mut out = format!("class {class}(Model):\n");
        if !about.is_empty() {
            out.push_str(&docstring(&[about.to_owned()], 4));
            out.push('\n');
        }
        let mut scope = names::of_model();
        for field in &object.fields {
            let name = scope.unique(&snake(&field.name));
            let mut ty = self.write(&field.ty, &format!("{class}{}", pascal(&field.name)), "");
            if !field.required && !ty.ends_with("None") && ty != "Any" {
                ty.push_str(" | None");
            }
            let value = match (name == field.name, field.required) {
                (true, true) => String::new(),
                (true, false) => " = None".to_owned(),
                (false, true) => format!(" = Field(alias={})", string(&field.name)),
                (false, false) => format!(" = Field(default=None, alias={})", string(&field.name)),
            };
            if value.contains("Field(") {
                self.imports.insert("Field");
            }
            out.push_str(&format!("    {name}: {ty}{value}\n"));
        }
        out
    }

    fn write_dict(&mut self, class: &str, object: &Object, about: &str) -> String {
        self.imports.insert("TypedDict");
        let write = |classes: &mut Self, field: &Field| {
            let ty = classes.write(&field.ty, &format!("{class}{}", pascal(&field.name)), "");
            if field.required { ty } else { format!("{}[{ty}]", classes.import("NotRequired")) }
        };
        if object.fields.iter().all(|field| is_name(&field.name)) {
            let mut out = format!("class {class}(TypedDict):\n");
            if !about.is_empty() {
                out.push_str(&docstring(&[about.to_owned()], 4));
                out.push('\n');
            }
            for field in &object.fields {
                let ty = write(self, field);
                out.push_str(&format!("    {}: {ty}\n", field.name));
            }
            return out;
        }
        // Some key is not a Python name: the other way to write the same. There the types
        // are text, which cannot hold escapes: those that need them get a name.
        let mut out = String::new();
        let mut keys = String::new();
        for field in &object.fields {
            let mut ty = self.write(&field.ty, &format!("{class}{}", pascal(&field.name)), "");
            if ty.contains(['\\', '\'']) {
                let alias = self.scope.unique(&format!("{class}{}", pascal(&field.name)));
                out.push_str(&format!("type {alias} = {ty}\n\n\n"));
                ty = alias;
            }
            if !field.required {
                ty = format!("{}[{ty}]", self.import("NotRequired"));
            }
            let quote = if ty.contains('"') { '\'' } else { '"' };
            keys.push_str(&format!("        {}: {quote}{ty}{quote},\n", string(&field.name)));
        }
        out + &format!("{class} = TypedDict(\n    \"{class}\",\n    {{\n{keys}    }},\n)\n")
    }
}
