//! One file of operations: a class to wait for the answer and another for `async`.

use std::collections::BTreeSet;

use abracadapi_plan::{Group, Named, Place, Scope, pascal};
use abracadapi_spec::{BodyKind, Location};

use crate::{
    classes::{Classes, Side},
    imports::{import, imports},
    method::{Argument, Method, Reply, Sources, style_name},
    names,
    text::{escape, string},
};

/// A group of operations as the client shows it.
pub struct Resource {
    pub attribute: String,
    pub class: String,
    /// Its module.
    pub file: String,
    /// The first operation that only reads, as an example for the README.
    pub example: Option<String>,
}

impl Resource {
    /// The import of its classes, from the package at `place`.
    pub fn import(&self, indent: usize, place: &str) -> String {
        let mut names = [format!("Async{}", self.class), self.class.clone()];
        names.sort_by_key(|name| name.to_lowercase());
        import(indent, &format!("{place}.{}", self.file), &names)
    }

    /// The attribute of who has the group.
    pub fn property(&self, prefix: &str, place: &str, client: &str) -> String {
        let class = format!("{prefix}{}", self.class);
        let module = format!("{place}.{}", self.file);
        format!(
            "\n    @cached_property\n    def {}(self) -> {class}:\n{}\n        return {class}({client})\n",
            self.attribute,
            import(8, &module, std::slice::from_ref(&class))
        )
    }
}

/// Writes the groups, with what they have in common.
pub struct Writer<'a> {
    pub models: Classes<'a>,
    pub params: Classes<'a>,
    /// The modules that are taken.
    pub names: Scope,
    /// Each module and its text.
    pub files: Vec<(String, String)>,
}

impl<'a> Writer<'a> {
    /// The group and those inside it.
    pub fn write(&mut self, attribute: String, group: Group<'a>) -> Resource {
        let file = self.names.unique(&group.name);
        let mut used = BTreeSet::new();
        let mut sources =
            Sources { models: &mut self.models, params: &mut self.params, imports: &mut used };
        let mut scope = names::of_group();
        let new =
            |named: Named<'a>| Method::new(scope.unique(&named.name), named, &file, &mut sources);
        let methods: Vec<Method> = group.methods.into_iter().map(new).collect();
        let inside = |one: Group<'a>| self.write(scope.unique(&one.label), one);
        let groups: Vec<Resource> = group.groups.into_iter().map(inside).collect();
        let (class, text) = write(&file, &methods, &groups, used);
        self.files.push((file.clone(), text));
        let example = methods.iter().find(|method| {
            method.operation.is_read_only()
                && !method.arguments.iter().any(|argument| argument.required)
        });
        let example = example.map(|method| format!("{}()", method.name));
        let example = example.or_else(|| groups.iter().find_map(|one| one.example.clone()));
        let example = example.map(|call| format!("{attribute}.{call}"));
        Resource { attribute, class, file, example }
    }
}

/// The name of the class and the text of the module.
fn write(
    group: &str,
    methods: &[Method],
    groups: &[Resource],
    mut used: BTreeSet<&'static str>,
) -> (String, String) {
    // The suffix keeps it apart from the client: an API called Items may have `items`.
    let class = format!("{}Resource", pascal(group));
    let mut classes = String::new();
    // The same without descriptions, where a word could look like a name in use.
    let mut code = String::new();
    for is_async in [false, true] {
        let (prefix, client) = if is_async { ("Async", "AsyncBase") } else { ("", "SyncBase") };
        classes.push_str(&format!(
            "\n\nclass {prefix}{class}:\n    def __init__(self, client: {client}) -> None:\n        \
             self._client = client\n"
        ));
        // First, so that no method hides what they use.
        for one in groups {
            classes.push_str(&one.property(prefix, "", "self._client"));
        }
        for method in methods {
            classes.push_str(&write_method(method, is_async, &method.docstring()));
            code.push_str(&write_method(method, is_async, ""));
        }
    }
    if methods.iter().any(|method| matches!(method.reply, Reply::Events(_))) {
        used.extend(["AsyncIterator", "Iterator"]);
    }
    used.extend((!groups.is_empty()).then_some("cached_property"));
    let mut groups: Vec<String> = groups.iter().map(|one| one.import(4, "")).collect();
    groups.sort();
    let groups = groups.concat();
    let text = format!(
        "\"\"\"The operations of ``{group}``.\"\"\"\n\nfrom __future__ import annotations\n\n{}{groups}{classes}",
        head(&code, &used)
    );
    (class, text)
}

fn head(classes: &str, used: &BTreeSet<&'static str>) -> String {
    let mentions = |name: &&str| classes.contains(*name);
    let types: Vec<&str> = ["models", "params"]
        .into_iter()
        .filter(|module| {
            // A path may say `/models.json`. The name of a class starts with a capital letter.
            let word = format!("{module}.");
            let mut after = classes.split(&word).skip(1);
            after.any(|text| text.starts_with(|first: char| first.is_ascii_uppercase()))
        })
        .collect();
    let types = if types.is_empty() {
        String::new()
    } else {
        format!("    from .. import {}\n", types.join(", "))
    };
    let pages: Vec<&str> = [("AsyncPage", "AsyncPage["), ("Page", " Page[")]
        .into_iter()
        .filter(|(_, mark)| classes.contains(mark))
        .map(|(name, _)| name)
        .collect();
    let pages = if pages.is_empty() {
        String::new()
    } else {
        format!("    from .._pages import {}\n", pages.join(", "))
    };
    let mut values: Vec<&str> = [("OMIT", "= OMIT"), ("Omit", "| Omit")]
        .into_iter()
        .filter(|(_, mark)| mentions(mark))
        .map(|(name, _)| name)
        .collect();
    values.extend(used.contains("Upload").then_some("Upload"));
    let values = if values.is_empty() {
        String::new()
    } else {
        format!("from .._values import {}\n", values.join(", "))
    };
    // No argument starts with an underscore, so `_v` is never one of them.
    let helpers = if classes.contains("_v.") { "from .. import _values as _v\n" } else { "" };
    let call = if classes.is_empty() { "" } else { "from .._base import Call\n" };
    let own = format!("{helpers}{call}{values}");
    let own = if own.is_empty() { own } else { format!("\n{own}") };
    let mut standard = used.clone();
    standard.insert("TYPE_CHECKING");
    format!(
        "{}{own}\nif TYPE_CHECKING:\n{types}    from .._async import AsyncBase\n{pages}    from .._sync import SyncBase\n",
        imports(&standard, Side::Input).replace("\nfrom ._values import Upload\n", "")
    )
}

fn write_method(method: &Method, is_async: bool, about: &str) -> String {
    let page = if is_async { "AsyncPage" } else { "Page" };
    let iterator = if is_async { "AsyncIterator" } else { "Iterator" };
    let (returns, send) = match &method.reply {
        Reply::Nothing => ("None".to_owned(), "_nothing(_call)".to_owned()),
        Reply::Text => ("str".to_owned(), "_text(_call)".to_owned()),
        Reply::Bytes => ("bytes".to_owned(), "_bytes(_call)".to_owned()),
        Reply::Json(ty) => (ty.clone(), format!("_json(_call, {ty})")),
        Reply::Events(ty) => (format!("{iterator}[{ty}]"), format!("_events(_call, {ty})")),
        Reply::Linked(item) => (format!("{page}[{item}]"), format!("_pages(_call, list[{item}])")),
        Reply::Cursor(all, item, parameter) => {
            (format!("{page}[{item}]"), format!("_cursor(_call, {all}, {})", string(parameter)))
        }
    };
    // An async generator is called without `await`.
    let is_stream = matches!(method.reply, Reply::Events(_));
    let (define, wait) = match is_async && !is_stream {
        true => ("async def", "await "),
        false => ("def", ""),
    };
    let import = if send.contains("models.") { "        from .. import models\n\n" } else { "" };
    format!(
        "\n    {define} {}{} -> {returns}:\n{about}{import}{}        return {wait}self._client.{send}\n",
        method.name,
        signature(&method.arguments),
        write_call(method),
    )
}

fn signature(arguments: &[Argument]) -> String {
    let by_position = arguments.iter().filter(|argument| argument.is_in_path);
    let by_name = arguments.iter().filter(|argument| !argument.is_in_path);
    let mut all = vec!["self".to_owned()];
    all.extend(by_position.map(Argument::declaration));
    let named: Vec<String> = by_name.map(Argument::declaration).collect();
    all.extend((!named.is_empty()).then(|| "*".to_owned()));
    all.extend(named);
    let line = all.join(", ");
    if line.len() < 70 {
        format!("({line})")
    } else {
        format!("(\n        {},\n    )", all.join(",\n        "))
    }
}

fn write_call(method: &Method) -> String {
    let operation = method.operation;
    let mut path = string(&operation.path);
    let mut parts = Vec::new();
    for argument in method.arguments.iter().filter(|argument| argument.is_in_path) {
        // Marks first: what is left of `{` in the document is only text.
        let wire = format!("{{{}}}", escape(&argument.wire));
        path = path.replace(&wire, &format!("\u{1}{}\u{2}", argument.name));
    }
    let has_values = path.contains('\u{1}');
    if has_values {
        path = path
            .replace('{', "{{")
            .replace('}', "}}")
            .replace('\u{1}', "{_v.segment(")
            .replace('\u{2}', ")}");
        path.insert(0, 'f');
    }
    parts.push(string(&operation.method));
    parts.push(path);
    for (location, keyword) in
        [(Location::Query, "query"), (Location::Header, "headers"), (Location::Cookie, "cookies")]
    {
        let of_place = method.arguments.iter().filter_map(|argument| match argument.place {
            Place::In(at, style) if at == location => Some((argument, style)),
            _ => None,
        });
        let one = |(argument, style): (&Argument, _)| {
            format!("({}, {}, {}),", string(&argument.wire), argument.name, style_name(style))
        };
        let values: Vec<String> = of_place.map(one).collect();
        if !values.is_empty() {
            parts.push(format!(
                "{keyword}=_v.query(\n                {}\n            )",
                values.join("\n                ")
            ));
        }
    }
    parts.extend(method.key.as_ref().map(|name| format!("key={}", string(name))));
    parts.extend(write_body(method));
    let line = parts.join(", ");
    if line.len() < 75 && !line.contains('\n') {
        return format!("        _call = Call({line})\n");
    }
    format!("        _call = Call(\n            {},\n        )\n", parts.join(",\n            "))
}

fn write_body(method: &Method) -> Vec<String> {
    let Some(body) = &method.operation.body else { return Vec::new() };
    let mut fields = method.arguments.iter().filter(|argument| argument.place == Place::Body);
    let value = if method.body_is_open {
        let one = |field: &Argument| {
            format!("                    {}: {},\n", string(&field.wire), field.name)
        };
        let fields: String = fields.map(one).collect();
        let or_none = if body.required { "" } else { " or OMIT" };
        format!("_v.given(\n                {{\n{fields}                }}\n            ){or_none}")
    } else {
        fields.next().map(|argument| argument.name.clone()).unwrap_or_default()
    };
    let mut parts = vec![format!("body={value}")];
    let kind = match body.kind {
        BodyKind::Json if body.content_type == "application/json" => return parts,
        BodyKind::Json => "json",
        BodyKind::Form => "form",
        BodyKind::Multipart => "multipart",
        BodyKind::Raw => "raw",
    };
    parts.push(format!("kind=\"{kind}\""));
    parts.push(format!("content_type={}", string(&body.content_type)));
    parts
}
