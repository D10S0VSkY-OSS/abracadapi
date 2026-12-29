use std::collections::{HashMap, HashSet};

use abracadapi_plan::{Argument, Method, Named, Place, Reply, credentials, groups};
use abracadapi_spec::{Api, Type};

use crate::{Change, Level, code, types::Types, types::Way};

struct Entry<'a> {
    /// As the SDKs call it: `items.get`
    name: String,
    method: Method<'a>,
}

/// What a program that calls `old` finds in `new`, the most important first.
pub fn compare(old: &Api, new: &Api) -> Vec<Change> {
    let mut types = Types::new(&old.document, &new.document);
    of_the_whole(old, new, &mut types.changes);
    let (before, after) = (entries(old), entries(new));
    for (key, one) in &before {
        match after.get(key) {
            Some(other) => of_operation(one, other, &mut types),
            None => types
                .add(Level::Breaking, format!("{} was removed ({})", code(&one.name), code(key))),
        }
    }
    for (key, one) in after.iter().filter(|(key, _)| !before.contains_key(*key)) {
        types.add(Level::New, format!("{} is new ({})", code(&one.name), code(key)));
    }
    let mut changes = types.finish();
    // A type that is sent and returned says some things twice: the worst one stays.
    changes.sort_by(|a, b| (a.level, &a.text).cmp(&(b.level, &b.text)));
    let mut seen = HashSet::new();
    changes.retain(|change| seen.insert(change.text.clone()));
    changes
}

/// By method and path. The name of a value in the path does not matter: `/items/{}`.
fn entries(api: &Api) -> HashMap<String, Entry<'_>> {
    let mut all = HashMap::new();
    for group in groups(&api.operations) {
        for Named { name, operation } in group.methods {
            let mut key = format!("{} ", operation.method);
            for (at, part) in operation.path.split('{').enumerate() {
                let fixed = part.split_once('}').filter(|_| at > 0);
                key += &fixed.map_or(part.to_owned(), |(_, rest)| format!("{{}}{rest}"));
            }
            let method = Method::new(&api.document, Named { name: name.clone(), operation });
            all.insert(key, Entry { name: format!("{}.{name}", group.name), method });
        }
    }
    all
}

fn of_the_whole(old: &Api, new: &Api, changes: &mut Vec<Change>) {
    let mut add = |level, text| changes.push(Change { level, text });
    if old.base_url != new.base_url {
        let url = new.base_url.as_deref().map_or("not in the document".to_owned(), code);
        add(Level::Other, format!("The address of the API is now {url}"));
    }
    let (before, after) = (credentials(old), credentials(new));
    let has = |all: &[abracadapi_plan::NamedCredential], one: &abracadapi_plan::NamedCredential| {
        all.iter().any(|other| other.name == one.name && other.auth == one.auth)
    };
    for one in before.iter().filter(|one| !has(&after, one)) {
        let text = "is gone, or goes in another place";
        add(Level::Breaking, format!("The credential {} {text}", code(&one.name)));
    }
    for one in after.iter().filter(|one| !before.iter().any(|other| other.name == one.name)) {
        add(Level::New, format!("The credential {} is new", code(&one.name)));
    }
    match (&old.oauth, &new.oauth) {
        (Some(_), None) => {
            add(Level::Breaking, "OAuth with client credentials was removed".to_owned());
        }
        (None, Some(_)) => add(Level::New, "OAuth with client credentials is new".to_owned()),
        _ => {}
    }
}

fn of_operation(old: &Entry, new: &Entry, types: &mut Types) {
    let name = code(&new.name);
    if old.name != new.name {
        types.add(Level::Breaking, format!("{} is now called {name}", code(&old.name)));
    }
    let (before, after) = (old.method.operation, new.method.operation);
    if before.public && !after.public {
        types.add(Level::Breaking, format!("{name} now asks for a credential"));
    }
    if after.deprecated && !before.deprecated {
        types.add(Level::Other, format!("{name} is deprecated"));
    }
    of_arguments(old, new, types);
    of_reply(&old.method.reply, &new.method.reply, &new.name, types);
}

fn of_arguments(old: &Entry, new: &Entry, types: &mut Types) {
    let in_path = |entry: &Entry| entry.method.arguments.iter().filter(|a| a.is_in_path()).count();
    // The values of a path go by position, and the paths have the same number of them.
    let paths = old.method.arguments.iter().zip(&new.method.arguments);
    for (one, other) in paths.take(in_path(old).min(in_path(new))) {
        types.compare(&one.ty, &other.ty, &label(new, other), Way::Sent);
    }
    let rest = |entry: &'_ Entry| -> Vec<Argument> {
        entry.method.arguments.iter().filter(|a| !a.is_in_path()).cloned().collect()
    };
    let (before, after) = (rest(old), rest(new));
    for one in &before {
        let place = label(new, one);
        let Some(other) = after.iter().find(|other| same(one, other)) else {
            types.add(Level::Breaking, format!("{} was removed", code(&place)));
            continue;
        };
        types.required(one.required, other.required, &place, Way::Sent);
        types.compare(&one.ty, &other.ty, &place, Way::Sent);
    }
    for other in after.iter().filter(|other| !before.iter().any(|one| same(one, other))) {
        types.is_new(other.required, &label(new, other), Way::Sent);
    }
}

fn label(entry: &Entry, argument: &Argument) -> String {
    format!("{}: {}", entry.name, argument.name)
}

/// Whether two arguments go in the same place of the request.
fn same(one: &Argument, other: &Argument) -> bool {
    let place = |argument: &Argument| match argument.place {
        Place::In(location, _) => Some(location),
        Place::Body => None,
    };
    one.wire == other.wire && place(one) == place(other)
}

fn of_reply(old: &Reply, new: &Reply, name: &str, types: &mut Types) {
    let ((before, one), (after, other)) = (shape(old), shape(new));
    if before != after {
        let text = format!("{} returned {before} and now returns {after}", code(name));
        types.add(Level::Breaking, text);
        return;
    }
    types.compare(one, other, &format!("{name}: result"), Way::Returned);
}

fn shape(reply: &Reply) -> (&'static str, &Type) {
    match reply {
        Reply::Nothing => ("nothing", &Type::Null),
        Reply::Text => ("text", &Type::Text),
        Reply::Bytes => ("a file", &Type::Bytes),
        Reply::Json(ty) => ("a value", ty),
        Reply::Events(ty) => ("events", ty),
        Reply::Linked(ty) => ("pages", ty),
        Reply::Cursor { page, .. } => ("pages with a cursor", page),
    }
}
