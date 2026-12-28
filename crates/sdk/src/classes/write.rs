//! The text of the classes.

use api2sdk_spec::{Field, Object, Type};

use super::{Classes, Side};
use crate::{
    imports::imports,
    names::{Scope, is_name, pascal, snake},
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
        // An alias right after the imports takes one line less than a class.
        if base.is_empty() && written.starts_with("\n\ntype") {
            written.remove(0);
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
        let mut scope = Scope::of_model();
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
        // Some key is not a Python name: the other way to write the same.
        let mut out = format!("{class} = TypedDict(\n    \"{class}\",\n    {{\n");
        for field in &object.fields {
            let ty = write(self, field);
            out.push_str(&format!("        {}: {},\n", string(&field.name), string(&ty)));
        }
        out + "    },\n)\n"
    }
}
