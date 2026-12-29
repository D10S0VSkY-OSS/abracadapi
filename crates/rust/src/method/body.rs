//! The body of a call.

use abracadapi_plan::{Method as Plan, Place};
use abracadapi_spec::{Body, BodyKind};

use super::inputs::{Input, Inputs};
use crate::{
    layout,
    text::string,
    types::{Types, Uploads},
};

pub fn write(inputs: &Inputs, plan: &Plan, types: &mut Types) -> String {
    let Some(body) = &plan.operation.body else { return String::new() };
    if plan.body_is_open {
        return write_fields(inputs, body, types);
    }
    let Some(whole) = inputs.all().find(|input| input.place == Place::Body) else {
        return String::new();
    };
    if whole.required {
        return write_whole(whole, &whole.value, body, 8, types);
    }
    let inside = write_whole(whole, "body", body, 12, types);
    format!("        if let Some(body) = {} {{\n{inside}        }}\n", whole.value)
}

/// A body whose fields are in `params`.
fn write_fields(inputs: &Inputs, body: &Body, types: &mut Types) -> String {
    match body.kind {
        BodyKind::Form => "        call.form(&params)?;\n".to_owned(),
        BodyKind::Multipart => {
            types.mention(None, "Form");
            let files: String = inputs.all().map(write_files).collect();
            let define = if files.is_empty() { "let form" } else { "let mut form" };
            format!(
                "        {define} = Form::of(&params)?;\n{files}        call.multipart(form);\n"
            )
        }
        BodyKind::Json | BodyKind::Raw => {
            let empty = if body.required { "" } else { "        call.drop_empty_body();\n" };
            write_json("&params", body, 8) + empty
        }
    }
}

fn write_files(input: &Input) -> String {
    let value = &input.value;
    let files = match (input.uploads, input.required) {
        (Uploads::None, _) => return String::new(),
        (Uploads::One, true) => format!("[&{value}]"),
        (Uploads::Many, false) => format!("{value}.iter().flatten()"),
        _ => format!("&{value}"),
    };
    layout::call(8, "form.files", &[string(&input.wire), files], ";")
}

fn write_whole(
    input: &Input,
    value: &str,
    body: &Body,
    indent: usize,
    types: &mut Types,
) -> String {
    let margin = " ".repeat(indent);
    match (body.kind, input.uploads) {
        (BodyKind::Json, _) => write_json(&format!("&{value}"), body, indent),
        (BodyKind::Form, _) => format!("{margin}call.form(&{value})?;\n"),
        (BodyKind::Raw, _) => {
            let arguments = [string(&body.content_type), value.to_owned()];
            layout::call(indent, "call.raw", &arguments, ";")
        }
        (BodyKind::Multipart, Uploads::None) => format!("{margin}call.multipart({value});\n"),
        // Some documents describe only the file, without the name of its field.
        (BodyKind::Multipart, uploads) => {
            types.mention(None, "Form");
            let files =
                if uploads == Uploads::One { format!("[&{value}]") } else { format!("&{value}") };
            format!(
                "{margin}let mut form = Form::default();\n{margin}form.files(\"file\", {files});\n\
                 {margin}call.multipart(form);\n"
            )
        }
    }
}

fn write_json(value: &str, body: &Body, indent: usize) -> String {
    if body.content_type == "application/json" {
        return layout::call(indent, "call.json", &[value.to_owned()], "?;");
    }
    let arguments = [string(&body.content_type), value.to_owned()];
    layout::call(indent, "call.json_as", &arguments, "?;")
}
