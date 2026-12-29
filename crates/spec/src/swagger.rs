//! Turns an OpenAPI 2.0 document (Swagger) into the same one in 3.0, so that the rest of the
//! program knows only one format.

use serde_json::{Map, Value, json};

use crate::parameter::text;

const METHODS: [&str; 7] = ["get", "head", "post", "put", "patch", "delete", "options"];
const FORM: &str = "application/x-www-form-urlencoded";
const FILES: &str = "multipart/form-data";
/// What a parameter says of itself. The rest is its type.
const OF_PARAMETER: [&str; 7] =
    ["name", "in", "description", "required", "collectionFormat", "allowEmptyValue", "schema"];

/// The document in 3.0. What it cannot place stays out, and the reader warns when it is missed.
pub(crate) fn upgrade(old: &Value) -> Value {
    let paths = old.get("paths").and_then(Value::as_object).into_iter().flatten();
    let paths: Map<_, _> = paths.map(|(path, item)| (path.clone(), path_item(old, item))).collect();
    let schemes = entries(old, "securityDefinitions").map(|(name, one)| (name, scheme(one)));
    let replies =
        entries(old, "responses").map(|(name, one)| (name, reply(one, &kinds(old, "produces"))));
    let mut new = json!({
        "openapi": "3.0.3",
        "paths": paths,
        "components": {
            "schemas": entries(old, "definitions")
                .map(|(name, one)| (name, one.clone()))
                .collect::<Map<_, _>>(),
            "securitySchemes": schemes.collect::<Map<_, _>>(),
            "responses": replies.collect::<Map<_, _>>(),
        },
    });
    if let Some(new) = new.as_object_mut() {
        new.extend(server(old).map(|url| ("servers".to_owned(), json!([{ "url": url }]))));
        let same = ["info", "tags", "security", "externalDocs"].into_iter();
        new.extend(same.filter_map(|key| Some((key.to_owned(), old.get(key)?.clone()))));
    }
    rename(&mut new);
    new
}

fn entries<'a>(holder: &'a Value, key: &str) -> impl Iterator<Item = (String, &'a Value)> {
    let all = holder.get(key).and_then(Value::as_object).into_iter().flatten();
    all.map(|(name, value)| (name.clone(), value))
}

fn list<'a>(holder: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    holder.get(key).and_then(Value::as_array).into_iter().flatten()
}

/// `https` goes first: a credential may travel there.
fn server(old: &Value) -> Option<String> {
    let base = text(old, "basePath");
    let host = text(old, "host");
    if host.is_empty() {
        return Some(base).filter(|base| !base.is_empty());
    }
    let schemes: Vec<&str> = list(old, "schemes").filter_map(Value::as_str).collect();
    let is_plain = schemes.contains(&"http") && !schemes.contains(&"https");
    let scheme = if is_plain { "http" } else { "https" };
    Some(format!("{scheme}://{host}/{}", base.trim_start_matches('/')))
}

/// The media types of a document or an operation.
fn kinds(holder: &Value, key: &str) -> Vec<String> {
    list(holder, key).filter_map(Value::as_str).map(str::to_owned).collect()
}

fn path_item(old: &Value, item: &Value) -> Value {
    let Some(all) = item.as_object() else { return Value::Null };
    let one = |(name, value): (&String, &Value)| match name.as_str() {
        "parameters" => None,
        method if METHODS.contains(&method) => Some((name.clone(), operation(old, item, value))),
        _ => Some((name.clone(), value.clone())),
    };
    all.iter().filter_map(one).collect::<Map<_, _>>().into()
}

fn operation(old: &Value, item: &Value, value: &Value) -> Value {
    let Some(mut new) = value.as_object().cloned() else { return Value::Null };
    let own = |key: &str| {
        let holder = if value.get(key).is_some() { value } else { old };
        kinds(holder, key)
    };
    let (takes, gives) = (own("consumes"), own("produces"));
    let all = parameters(old, item, value);
    let is = |place: &'static str| {
        move |one: &&Value| one.get("in").and_then(Value::as_str) == Some(place)
    };
    let fields: Vec<&Value> = all.iter().filter(is("formData")).collect();
    let body = all.iter().find(is("body")).map(|body| whole_body(body, &takes));
    let body = body.or_else(|| (!fields.is_empty()).then(|| form(&fields, &takes)));
    new.extend(body.map(|body| ("requestBody".to_owned(), body)));
    let rest = all.iter().filter(|one| !is("formData")(one) && !is("body")(one)).map(parameter);
    new.insert("parameters".to_owned(), rest.collect());
    let replies = entries(value, "responses").map(|(code, one)| (code, reply(one, &gives)));
    new.insert("responses".to_owned(), replies.collect::<Map<_, _>>().into());
    new.remove("consumes");
    new.remove("produces");
    new.into()
}

/// Those of the path and the operation, with the shared ones in place of their reference: a
/// body is not a parameter in 3.0, so it cannot be pointed at as one.
fn parameters(old: &Value, item: &Value, operation: &Value) -> Vec<Value> {
    let mut found: Vec<Value> = Vec::new();
    for one in list(item, "parameters").chain(list(operation, "parameters")) {
        let shared = text(one, "$ref");
        let shared = shared.strip_prefix("#/parameters/").map(|name| name.replace("~1", "/"));
        let shared = shared.and_then(|name| old.get("parameters")?.get(name.replace("~0", "~")));
        let new = shared.unwrap_or(one).clone();
        let key = |one: &Value| (text(one, "name"), text(one, "in"));
        match found.iter_mut().find(|old| key(old) == key(&new)) {
            Some(old) if !text(&new, "name").is_empty() => *old = new,
            _ => found.push(new),
        }
    }
    found
}

/// The type of a parameter, which 2.0 writes among the rest.
fn schema(one: &Value) -> Value {
    if let Some(schema) = one.get("schema") {
        return schema.clone();
    }
    let all = one.as_object().into_iter().flatten();
    let ty = all.filter(|(key, _)| !OF_PARAMETER.contains(&key.as_str()));
    ty.map(|(key, value)| (key.clone(), value.clone())).collect::<Map<_, _>>().into()
}

fn parameter(one: &Value) -> Value {
    if one.get("$ref").is_some() {
        return one.clone();
    }
    let mut new = json!({ "schema": schema(one) });
    let Some(all) = new.as_object_mut() else { return new };
    let same = ["name", "in", "description", "required"].into_iter();
    all.extend(same.filter_map(|key| Some((key.to_owned(), one.get(key)?.clone()))));
    if one.get("in").and_then(Value::as_str) == Some("query") {
        let (style, explode) = match one.get("collectionFormat").and_then(Value::as_str) {
            Some("multi") => ("form", true),
            Some("ssv") => ("spaceDelimited", false),
            Some("pipes") => ("pipeDelimited", false),
            _ => ("form", false),
        };
        all.insert("style".to_owned(), style.into());
        all.insert("explode".to_owned(), explode.into());
    }
    new
}

fn content(kinds: &[String], usual: &str, schema: &Value) -> Value {
    let usual = [usual.to_owned()];
    let kinds = if kinds.is_empty() { &usual } else { kinds };
    let all = kinds.iter().map(|kind| (kind.clone(), json!({ "schema": schema })));
    all.collect::<Map<_, _>>().into()
}

fn whole_body(one: &Value, takes: &[String]) -> Value {
    json!({
        "description": text(one, "description"),
        "required": one.get("required") == Some(&Value::Bool(true)),
        "content": content(takes, "application/json", &schema(one)),
    })
}

fn form(fields: &[&Value], takes: &[String]) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    let mut has_file = false;
    for one in fields {
        let (name, mut ty) = (text(one, "name"), schema(one));
        has_file |= ty.get("type").and_then(Value::as_str) == Some("file");
        if let (Some(ty), Some(about)) = (ty.as_object_mut(), one.get("description")) {
            ty.insert("description".to_owned(), about.clone());
        }
        if one.get("required") == Some(&Value::Bool(true)) {
            required.push(name.clone());
        }
        properties.insert(name, ty);
    }
    // Many documents have the same `consumes` for all, with JSON in it. Fields are never JSON.
    let is_form = takes.iter().any(|kind| kind.starts_with(FORM));
    let is_multipart = has_file || (!is_form && takes.iter().any(|kind| kind.starts_with(FILES)));
    let kind = if is_multipart { FILES } else { FORM };
    let schema = json!({ "type": "object", "properties": properties, "required": required });
    json!({ "required": !required.is_empty(), "content": { kind: { "schema": schema } } })
}

fn reply(one: &Value, gives: &[String]) -> Value {
    let Some(mut new) = one.as_object().cloned() else { return Value::Null };
    if let Some(schema) = new.remove("schema") {
        new.insert("content".to_owned(), content(gives, "application/json", &schema));
    }
    new.into()
}

fn scheme(old: &Value) -> Value {
    let flow = match (text(old, "type").as_str(), text(old, "flow").as_str()) {
        ("basic", _) => return json!({ "type": "http", "scheme": "basic" }),
        ("oauth2", "application") => "clientCredentials",
        ("oauth2", "accessCode") => "authorizationCode",
        ("oauth2", "password") => "password",
        ("oauth2", _) => "implicit",
        _ => return old.clone(),
    };
    let scopes = old.get("scopes").cloned().unwrap_or(json!({}));
    let mut inside = json!({ "scopes": scopes });
    if let Some(inside) = inside.as_object_mut() {
        let urls = ["authorizationUrl", "tokenUrl"].into_iter();
        inside.extend(urls.filter_map(|key| Some((key.to_owned(), old.get(key)?.clone()))));
    }
    json!({ "type": "oauth2", "description": text(old, "description"), "flows": { flow: inside } })
}

/// Points each reference to its new place, and writes the types as 3.0 does.
fn rename(value: &mut Value) {
    match value {
        Value::Array(all) => all.iter_mut().for_each(rename),
        Value::Object(all) => {
            all.values_mut().for_each(rename);
            rename_type(all);
        }
        _ => {}
    }
}

fn rename_type(all: &mut Map<String, Value>) {
    if let Some(Value::String(reference)) = all.get_mut("$ref") {
        let places = [
            ("#/definitions/", "#/components/schemas/"),
            ("#/responses/", "#/components/responses/"),
        ];
        let found = places
            .iter()
            .find_map(|(old, new)| Some(format!("{new}{}", reference.strip_prefix(old)?)));
        *reference = found.unwrap_or_else(|| std::mem::take(reference));
    }
    if all.get("type").and_then(Value::as_str) == Some("file") {
        all.insert("type".to_owned(), "string".into());
        all.insert("format".to_owned(), "binary".into());
    }
    if let Some(Value::Bool(is_null)) = all.get("x-nullable").cloned() {
        all.insert("nullable".to_owned(), is_null.into());
    }
    if let Some(Value::String(name)) = all.get("discriminator").cloned()
        && all.contains_key("properties")
    {
        all.insert("discriminator".to_owned(), json!({ "propertyName": name }));
    }
}
