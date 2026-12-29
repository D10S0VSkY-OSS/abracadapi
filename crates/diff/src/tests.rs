use abracadapi_spec::{Api, Document};
use serde_json::{Value, json};

use crate::{Level, compare, next_version, report};

/// An API with one operation that sends and returns these fields of a `Pet`.
fn api(sent: Value, returned: Value) -> Value {
    let body = |schema| json!({ "content": { "application/json": { "schema": schema } } });
    let object = |fields| json!({ "type": "object", "required": ["id"], "properties": fields });
    json!({
        "openapi": "3.0.3",
        "info": { "title": "T", "version": "1.2.0" },
        "paths": { "/pets/{id}": { "post": {
            "operationId": "pets/update", "tags": ["pets"],
            "parameters": [{ "name": "id", "in": "path", "schema": { "type": "string" } }],
            "requestBody": body(object(sent)),
            "responses": { "200": body(json!({ "$ref": "#/components/schemas/Pet" })) },
        } } },
        "components": { "schemas": { "Pet": object(returned) } },
    })
}

fn changes(old: &Value, new: &Value) -> Vec<(Level, String)> {
    let [old, new] =
        [old, new].map(|one| Api::new(Document::from_value(one.clone()).unwrap()).unwrap());
    compare(&old, &new).into_iter().map(|one| (one.level, one.text)).collect()
}

fn sent(old: Value, new: Value) -> Vec<(Level, String)> {
    changes(&api(old, json!({})), &api(new, json!({})))
}

fn returned(old: Value, new: Value) -> Vec<(Level, String)> {
    changes(&api(json!({}), old), &api(json!({}), new))
}

#[test]
fn the_same_document_has_no_changes() {
    let loops = json!({ "id": {}, "all": { "type": "array", "items": {
        "$ref": "#/components/schemas/Pet" } } });
    assert_eq!(returned(loops.clone(), loops), []);
}

#[test]
fn what_is_safe_depends_on_who_sends_it() {
    let few = json!({ "a": { "type": "string", "enum": ["x"] } });
    let many = json!({ "a": { "type": "string", "enum": ["x", "y"] } });
    let level = |found: Vec<(Level, String)>| found.into_iter().map(|one| one.0).min().unwrap();
    assert_eq!(level(sent(few.clone(), many.clone())), Level::New);
    assert_eq!(level(sent(many.clone(), few.clone())), Level::Breaking);
    assert_eq!(level(returned(few.clone(), many.clone())), Level::New);
    assert_eq!(level(returned(many, few)), Level::Other);

    let [int, float] = ["integer", "number"].map(|name| json!({ "a": { "type": name } }));
    assert_eq!(level(sent(int.clone(), float.clone())), Level::Other);
    assert_eq!(level(sent(float.clone(), int.clone())), Level::Breaking);
    assert_eq!(level(returned(int.clone(), float.clone())), Level::Breaking);
    assert_eq!(level(returned(float, int)), Level::Other);

    let text = json!({ "a": { "type": "string" } });
    let maybe = json!({ "a": { "type": "string", "nullable": true } });
    assert_eq!(level(sent(text.clone(), maybe.clone())), Level::New);
    assert_eq!(level(sent(maybe.clone(), text.clone())), Level::Breaking);
    assert_eq!(level(returned(text.clone(), maybe.clone())), Level::Breaking);
    assert_eq!(level(returned(maybe, text)), Level::Other);
}

#[test]
fn fields_come_and_go() {
    let [a, b] = ["a", "b"].map(|name| json!({ name: { "type": "string" } }));
    let removed = (Level::Breaking, "`Pet.a` was removed".to_owned());
    assert_eq!(returned(a.clone(), b.clone()), [removed, (Level::New, "`Pet.b` is new".into())]);
    let id = json!({ "a": { "type": "string" }, "id": { "type": "integer" } });
    let needed = "`pets.update: id` is new and required";
    // The body is optional, so its fields are too.
    assert_eq!(sent(a.clone(), id.clone()), [(Level::New, "`pets.update: id` is new".into())]);
    let found = changes(&with_body(&a), &with_body(&id));
    assert_eq!(found, [(Level::Breaking, needed.to_owned())]);
}

fn with_body(fields: &Value) -> Value {
    let mut all = api(fields.clone(), json!({}));
    all["paths"]["/pets/{id}"]["post"]["requestBody"]["required"] = json!(true);
    all
}

#[test]
fn operations_come_and_go_and_change_their_name() {
    let old = api(json!({}), json!({}));
    let mut new = old.clone();
    let paths = new["paths"].as_object_mut().unwrap();
    let operation = paths.remove("/pets/{id}").unwrap();
    // The name of a value of the path is not part of the call.
    paths.insert("/pets/{pet}".into(), operation.clone());
    new["paths"]["/pets/{pet}"]["post"]["parameters"][0]["name"] = json!("pet");
    assert_eq!(changes(&old, &new), []);

    new["paths"]["/pets/{pet}"]["post"]["operationId"] = json!("pets/save");
    let text = "`pets.update` is now called `pets.save`";
    assert_eq!(changes(&old, &new), [(Level::Breaking, text.to_owned())]);

    new["paths"] = json!({ "/others": operation });
    let found = changes(&old, &new);
    assert!(
        found.contains(&(Level::Breaking, "`pets.update` was removed (`POST /pets/{}`)".into()))
    );
    assert!(found.contains(&(Level::New, "`pets.update` is new (`POST /others`)".into())));
}

#[test]
fn a_name_of_the_document_is_only_text() {
    let new = json!({ "id": {}, "x`\n# @someone [a](http://b)": { "type": "string" } });
    let [(_, text)] = &returned(json!({ "id": {} }), new)[..] else { unreachable!() };
    assert_eq!(text, "`Pet.x  # @someone [a](http://b)` is new");
}

#[test]
fn the_next_version() {
    let old = api(json!({}), json!({ "id": {} }));
    let next = |new: &Value, current: &str| {
        let [old, new] =
            [&old, new].map(|one| Api::new(Document::from_value(one.clone()).unwrap()).unwrap());
        let all = compare(&old, &new);
        assert!(report(&all, &old.version, &new.version).contains(match all.is_empty() {
            true => "Nothing changes",
            false => "Next version: **",
        }));
        let said = (old.version != new.version).then_some(new.version.as_str());
        next_version(&all, current, said)
    };
    let new = api(json!({}), json!({ "id": {}, "a": {} }));
    assert_eq!(next(&old, "1.2.0"), None);
    assert_eq!(next(&new, "1.2.0").as_deref(), Some("1.3.0"));
    assert_eq!(next(&new, "2022-11-28"), None);
    let mut broken = old.clone();
    broken["paths"] = json!({});
    assert_eq!(next(&broken, "1.2.0").as_deref(), Some("2.0.0"));
    assert_eq!(next(&broken, "0.4.1").as_deref(), Some("0.5.0"));
    broken["info"]["version"] = json!("3.0");
    assert_eq!(next(&broken, "1.2.0").as_deref(), Some("3.0.0"));
}
