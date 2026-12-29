//! One operation: a function that builds its call and sends it.

mod body;
mod inputs;

use abracadapi_plan::{Method as Plan, Named, Place, Reply};
use abracadapi_spec::{Location, Operation, Style, summary};

use crate::{
    docs::{code, docs},
    layout, names,
    text::{fixed_path, string},
    types::{Hint, Side, Spot, Types},
};
use inputs::Inputs;

pub struct Method<'a> {
    pub name: String,
    pub operation: &'a Operation,
    pub text: String,
    /// What goes between the parentheses of an example, if no value is needed.
    pub example: Option<&'static str>,
}

impl<'a> Method<'a> {
    pub fn new(name: String, named: Named<'a>, group: &str, types: &mut Types) -> Self {
        let mut plan = Plan::new(types.doc(), named);
        let key = plan.take_key();
        let operation = plan.operation;
        let class = format!("{group}{}", names::class(&name));
        for name in ["Call", "Method", "Result"] {
            types.mention(None, name);
        }
        let (returns, send) = write_reply(&plan.reply, &format!("{class}Reply"), types);
        let inputs = Inputs::new(&plan, &class, &format!("{group}::{name}"), types);
        let key = key.map(|name| layout::call(8, "call.idempotent", &[string(&name)], ";"));
        let values = write_values(&inputs, types)
            + &key.unwrap_or_default()
            + &body::write(&inputs, &plan, types);
        let head = layout::signature(
            4,
            &format!("pub async fn {name}"),
            &inputs.signature,
            &format!(" -> Result<{returns}> {{"),
        );
        let text = format!(
            "{}{}{head}{}{values}        self.http.{send}.await\n    }}\n",
            write_docs(operation, &inputs),
            if operation.deprecated { "    #[deprecated]\n" } else { "" },
            write_path(&inputs, operation, !values.is_empty(), types),
        );
        Self { name, operation, text, example: inputs.example() }
    }
}

fn write_docs(operation: &Operation, inputs: &Inputs) -> String {
    let call = code(&format!("{} {}", operation.method, operation.path));
    let mut parts = vec![summary(&operation.summary, 90), summary(&operation.description, 500)];
    parts.dedup();
    parts.push(call);
    let about = inputs.own.iter().filter(|input| !input.about.is_empty());
    parts.extend(about.map(|input| format!("{}: {}", code(&input.name), input.about)));
    docs(&parts, 4)
}

/// `let call = Call::new(Method::GET, format!("/items/{id}"));`
fn write_path(
    inputs: &Inputs,
    operation: &Operation,
    is_changed: bool,
    types: &mut Types,
) -> String {
    let mut out = String::new();
    // No `{` of the document is left here, so those that follow are ours.
    let mut path = fixed_path(&operation.path);
    let mut has_values = false;
    for input in inputs.all().filter(|input| input.is_in_path()) {
        types.mention(None, "segment");
        has_values = true;
        let name = &input.name;
        let value = format!("&{}", input.value);
        out.push_str(&layout::assign(8, &format!("let {name}"), "segment", &value, "?;"));
        path = path.replace(&fixed_path(&format!("{{{}}}", input.wire)), &format!("{{{name}}}"));
    }
    let text = format!("\"{path}\"");
    let path = if has_values { format!("format!({text})") } else { text.clone() };
    let call = if is_changed { "let mut call = Call::new" } else { "let call = Call::new" };
    let method = format!("Method::{}", operation.method);
    let line = layout::call(8, call, &[method.clone(), path.clone()], ";");
    if line.lines().count() == 1 || !has_values {
        return out + &line;
    }
    out + &layout::assign(8, "let path", "format!", &text, ";")
        + &format!("        {call}({method}, path);\n")
}

fn write_values(inputs: &Inputs, types: &mut Types) -> String {
    let mut out = String::new();
    for input in inputs.all() {
        let Place::In(location, style) = input.place else { continue };
        let function = match location {
            Location::Path => continue,
            Location::Query => "query",
            Location::Header => "header",
            Location::Cookie => "cookie",
        };
        types.mention(None, "Style");
        let style = match style {
            Style::Repeat => "Style::Repeat",
            Style::Comma => "Style::Comma",
            Style::Space => "Style::Space",
            Style::Pipe => "Style::Pipe",
            Style::Deep => "Style::Deep",
            Style::Json => "Style::Json",
        };
        let arguments = [string(&input.wire), format!("&{}", input.value), style.to_owned()];
        out.push_str(&layout::call(8, &format!("call.{function}"), &arguments, "?;"));
    }
    out
}

/// What the function returns, and what sends the call.
fn write_reply(reply: &Reply, hint: &str, types: &mut Types) -> (String, String) {
    let spot = Spot { file: None, side: Side::Models, owner: None, by_value: true };
    let mut write = |ty| types.write(ty, Hint { parent: hint, field: "" }, spot).whole();
    let (returns, send) = match reply {
        Reply::Nothing => ("()".to_owned(), "nothing(call)".to_owned()),
        Reply::Text => ("String".to_owned(), "text(call)".to_owned()),
        Reply::Bytes => ("Vec<u8>".to_owned(), "bytes(call)".to_owned()),
        Reply::Json(ty) => (write(ty), "json(call)".to_owned()),
        Reply::Events(ty) => (format!("Events<{}>", write(ty)), "events(call)".to_owned()),
        Reply::Linked(ty) => (format!("Page<{}>", write(ty)), "page(call)".to_owned()),
        Reply::Cursor { item, parameter, .. } => {
            let item = write(item);
            (format!("Page<{item}>"), format!("cursor(call, {})", string(parameter)))
        }
    };
    match reply {
        Reply::Events(_) => types.mention(None, "Events"),
        Reply::Linked(_) | Reply::Cursor { .. } => types.mention(None, "Page"),
        _ => {}
    }
    (returns, send)
}
