//! Which group each operation belongs to and what its method is called.

use std::collections::HashSet;

use abracadapi_spec::{Operation, ReplyKind, fixed_parts as fixed, is_version, without_accents};

use crate::snake;

/// The operations of one part of the API.
pub struct Group<'a> {
    /// In `snake_case`, and it may be a word that the language keeps for itself. A group inside
    /// another starts with the name of that one: `chat_completions`.
    pub name: String,
    /// Its name inside that one: `completions`.
    pub label: String,
    /// None, when it is only there for the groups that it has.
    pub methods: Vec<Named<'a>>,
    pub groups: Vec<Group<'a>>,
}

#[derive(Clone)]
pub struct Named<'a> {
    /// The same, and two methods of a group may share it.
    pub name: String,
    pub operation: &'a Operation,
}

/// The operations by group, in the order of the document.
pub fn groups(operations: &[Operation]) -> Vec<Group<'_>> {
    let mut groups: Vec<Group> = Vec::new();
    // Which paths can be read, to look at them once.
    let readable: HashSet<&str> = operations
        .iter()
        .filter(|operation| operation.method == "GET")
        .map(|operation| operation.path.as_str())
        .collect();
    for operation in operations {
        if let Some(group) = find(&mut groups, "", &path(operation)) {
            let is_readable = readable.contains(operation.path.as_str());
            let name = method(operation, &group.name, is_readable);
            group.methods.push(Named { name, operation });
        }
    }
    groups.iter_mut().for_each(keep_the_chosen);
    groups
}

/// The group at the end of the path, which is made when it is new.
fn find<'a, 'b>(
    groups: &'b mut Vec<Group<'a>>,
    above: &str,
    path: &[String],
) -> Option<&'b mut Group<'a>> {
    let (label, rest) = path.split_first()?;
    let at = groups.iter().position(|group| group.label == *label).unwrap_or_else(|| {
        let name = if above.is_empty() { label.clone() } else { format!("{above}_{label}") };
        groups.push(Group { name, label: label.clone(), methods: Vec::new(), groups: Vec::new() });
        groups.len() - 1
    });
    let group = groups.get_mut(at)?;
    if rest.is_empty() { Some(group) } else { find(&mut group.groups, &group.name, rest) }
}

/// A name that a person chose is not lost because another method, earlier in the document, has it.
fn keep_the_chosen(group: &mut Group) {
    let is_chosen = |one: &&Named| one.operation.name.is_some();
    let chosen: HashSet<String> =
        group.methods.iter().filter(is_chosen).map(|one| one.name.clone()).collect();
    for one in group.methods.iter_mut().filter(|one| one.operation.name.is_none()) {
        if chosen.contains(&one.name) {
            one.name.push_str("_2");
        }
    }
    group.groups.iter_mut().for_each(keep_the_chosen);
}

/// The groups that the operation is in, from the outside.
fn path(operation: &Operation) -> Vec<String> {
    let clean = |name: &str| snake(&without_accents(name));
    match &operation.name {
        Some(name) => name.groups.iter().map(|name| clean(name)).collect(),
        None => vec![clean(operation.area())],
    }
}

fn method(operation: &Operation, group: &str, is_readable: bool) -> String {
    if let Some(name) = &operation.name {
        return snake(&name.method);
    }
    if is_made_from_path(operation) {
        return from_path(operation, group, is_readable);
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
    let short = short.unwrap_or(&name);
    // One of several words is not there by chance: Kubernetes repeats `core_v1` in all.
    match group.contains('_') {
        true => short.replacen(&format!("_{group}_"), "_", 1),
        false => short.to_owned(),
    }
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
