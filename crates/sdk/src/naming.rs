//! Which group each operation belongs to and what its method is called.

use api2sdk_spec::{Operation, ReplyKind};

use crate::names::{Scope, snake};

/// What a client already has under its own name.
const OF_CLIENT: [&str; 2] = ["send", "close"];

pub struct Named<'a> {
    pub method: String,
    pub operation: &'a Operation,
}

/// The operations by group, in the order of the document.
pub fn groups(operations: &[Operation]) -> Vec<(String, Vec<Named<'_>>)> {
    let mut groups: Vec<(String, Scope, Vec<Named>)> = Vec::new();
    for operation in operations {
        let group = Scope::with(&OF_CLIENT).unique(&group(operation));
        let at = groups.iter().position(|(name, ..)| *name == group);
        let at = at.unwrap_or_else(|| {
            groups.push((group.clone(), Scope::default(), Vec::new()));
            groups.len() - 1
        });
        let Some((_, scope, named)) = groups.get_mut(at) else { continue };
        named.push(Named {
            method: scope.unique_method(&method(operation, &group, operations)),
            operation,
        });
    }
    groups.into_iter().map(|(name, _, named)| (name, named)).collect()
}

fn group(operation: &Operation) -> String {
    let first = operation.tags.first().map(String::as_str);
    let fixed = fixed(&operation.path);
    snake(first.or(fixed.first().copied()).unwrap_or("api"))
}

/// The fixed parts of a path, without `api` and the version.
fn fixed(path: &str) -> Vec<&str> {
    let parts = path.split('/').filter(|part| !part.is_empty() && !part.contains('{'));
    parts.skip_while(|part| *part == "api" || is_version(part)).collect()
}

fn is_version(part: &str) -> bool {
    let number = part.strip_prefix('v').unwrap_or_default();
    number.starts_with(|c: char| c.is_ascii_digit())
}

fn method(operation: &Operation, group: &str, all: &[Operation]) -> String {
    if is_made_from_path(operation) {
        let is_read = |other: &Operation| other.method == "GET" && other.path == operation.path;
        return from_path(operation, group, all.iter().any(is_read));
    }
    // `issues/list-comments` and `issues.list_comments`
    if let Some((_, name)) = operation.id.rsplit_once(['/', '.']) {
        return snake(name);
    }
    let name = snake(&operation.id);
    let one = group.strip_suffix('s').unwrap_or(group);
    let ends = [format!("_{group}"), format!("_{one}")];
    let starts = [format!("{group}_"), format!("{one}_")];
    let short = ends.iter().find_map(|end| name.strip_suffix(end.as_str()));
    let short = short.or_else(|| starts.iter().find_map(|start| name.strip_prefix(start.as_str())));
    short.unwrap_or(&name).to_owned()
}

/// Whether the id only repeats the method and the path, as in `GetCustomersCustomer`
/// or FastAPI's `read_items_items_get`.
fn is_made_from_path(operation: &Operation) -> bool {
    let letters = |text: &str| -> String {
        text.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase()
    };
    let id = letters(&operation.id);
    let path = letters(&operation.path);
    let short = letters(
        &operation
            .path
            .split('/')
            .skip_while(|part| part.is_empty() || *part == "api" || is_version(part))
            .collect::<String>(),
    );
    let verb = letters(&operation.method);
    [&path, &short].iter().any(|path| {
        id == format!("{verb}{path}")
            || (id.ends_with(&format!("{path}{verb}")) && !path.is_empty())
    })
}

/// `GET /customers/{id}/sources` in `customers` is `list_sources`; `is_thing` says
/// that the path can be read, so a `POST` to it is not an action.
fn from_path(operation: &Operation, group: &str, is_thing: bool) -> String {
    let fixed: Vec<String> = fixed(&operation.path).into_iter().map(snake).collect();
    let own = fixed.strip_prefix(&[group.to_owned()][..]).unwrap_or(&fixed);
    let one = operation.path.trim_end_matches('/').ends_with('}');
    let verb = verb(operation, one, own.is_empty());
    let Some((last, before)) = own.split_last() else { return verb.to_owned() };
    if last == "search" || (operation.method == "POST" && !one && !is_thing && !last.ends_with('s'))
    {
        return [std::slice::from_ref(last), before].concat().join("_");
    }
    let is_plural = last.ends_with('s') && !last.ends_with("ss");
    let verb = if verb == "create" && !is_plural { "update" } else { verb };
    let last = if verb == "list" { last.clone() } else { singular(last) };
    format!("{verb}_{}", [before, &[last]].concat().join("_"))
}

fn verb(operation: &Operation, one: bool, whole: bool) -> &'static str {
    match (operation.method.as_str(), one) {
        ("GET", true) => "get",
        ("GET", false) if returns_many(operation) => "list",
        ("GET", false) => "get",
        ("POST", true) => "update",
        ("POST", false) => "create",
        ("PUT", _) => "replace",
        ("PATCH", _) => "update",
        ("DELETE", false) if whole => "delete_all",
        ("DELETE", _) => "delete",
        ("HEAD", _) => "head",
        _ => "options",
    }
}

/// A list, or an object with a list under `data`, `items` or `results`.
fn returns_many(operation: &Operation) -> bool {
    let schema = &operation.reply.schema;
    let is_list = |schema: &serde_json::Value| schema.get("type").is_some_and(|t| t == "array");
    let holders = ["data", "items", "results"];
    let inside = |name: &&str| schema.pointer(&format!("/properties/{name}")).is_some_and(is_list);
    operation.reply.kind == ReplyKind::Json && (is_list(schema) || holders.iter().any(inside))
}

fn singular(word: &str) -> String {
    if let Some(start) = word.strip_suffix("ies") {
        return format!("{start}y");
    }
    let is_plural = !["ss", "us", "is"].iter().any(|end| word.ends_with(end));
    word.strip_suffix('s').filter(|_| is_plural).unwrap_or(word).to_owned()
}
