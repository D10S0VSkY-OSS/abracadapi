use crate::{Api, Auth, BodyKind, Document, Field, Object, ReplyKind, Style, Type};
use serde_json::{Value, json};

fn api(extra: Value) -> Api {
    let mut root = json!({ "openapi": "3.0.3", "info": { "title": "T", "version": "1" } });
    let map = root.as_object_mut().unwrap();
    map.extend(extra.as_object().unwrap().clone());
    Api::new(Document::from_value(root).unwrap()).unwrap()
}

fn read(schema: Value) -> Type {
    let document = json!({
        "openapi": "3.0.3",
        "components": { "schemas": {
            "Pet": { "type": "object", "properties": { "name": { "type": "string" } } },
            "Loop": { "allOf": [{ "$ref": "#/components/schemas/Loop" }] },
        } },
    });
    Type::read(&Document::from_value(document).unwrap(), &schema)
}

#[test]
fn refuses_what_it_cannot_read() {
    for (text, reason) in [
        ("{\"swagger\": \"1.2\"}", "no `openapi` field"),
        ("openapi: 4.0.0", "not supported"),
        ("{}", "no `openapi` field"),
        ("{", "not valid JSON"),
    ] {
        let error = format!("{:#}", Document::parse(text).unwrap_err());
        assert!(error.contains(reason), "{text}: {error}");
    }
}

#[test]
fn reads_large_yaml_but_no_alias_bombs() {
    let large = format!("openapi: 3.0.3\nx-all:\n{}", "- a\n".repeat(1_100_000));
    assert!(Document::parse(&large).is_ok());

    let mut bomb = "openapi: 3.0.3\nx0: &x0 [a, a, a, a, a, a, a, a, a, a]\n".to_owned();
    for at in 1..12 {
        let again = format!("*x{}, ", at - 1).repeat(10);
        bomb += &format!("x{at}: &x{at} [{again}]\n");
    }
    assert!(Document::parse(&bomb).is_err());
}

#[test]
fn reads_yaml_as_version_1_2() {
    let document = Document::parse("openapi: 3.0.3\nx: [on, no, y, 1_0, true, 10]").unwrap();
    assert_eq!(document.root()["x"], json!(["on", "no", "y", "1_0", true, 10]));
    // Numbers that no integer of 64 bits holds, as in JSON.
    let text = "openapi: 3.0.3\nx: [18446744073709552000, -9223372036854776000, 1.5, null, -1]";
    let document = Document::parse(text).unwrap();
    let numbers = json!([18446744073709552000.0, -9223372036854776000.0, 1.5, null, -1]);
    assert_eq!(document.root()["x"], numbers);
}

#[test]
fn never_opens_other_files() {
    let document = Document::from_value(json!({ "openapi": "3.1.0" })).unwrap();
    for reference in ["other.yaml#/x", "file:///etc/passwd", "https://example.com/a.json"] {
        let error = document.lookup(reference).unwrap_err().to_string();
        assert!(error.contains("not supported"), "{error}");
    }
}

#[test]
fn a_broken_operation_is_a_warning_and_the_rest_stays() {
    let api = api(json!({ "paths": {
        "/a": { "get": { "parameters": [{ "$ref": "#/nowhere" }] } },
        "/b": { "get": {} },
    } }));
    assert_eq!(api.operations.len(), 1);
    assert!(api.warnings[0].contains("get /a was left out"), "{:?}", api.warnings);
}

#[test]
fn operations_get_unique_ids() {
    let one = json!({ "operationId": "same" });
    let api = api(json!({ "paths": {
        "/a": { "get": one, "post": one }, "/b/{id}": { "delete": {} },
    } }));
    let ids: Vec<_> = api.operations.iter().map(|operation| operation.id.as_str()).collect();
    assert_eq!(ids, ["same", "same_2", "delete_b_id"]);
}

#[test]
fn parameters_of_the_operation_win_over_those_of_the_path() {
    let api = api(json!({ "paths": { "/a": {
        "parameters": [{ "name": "q", "in": "query" }, { "name": "Accept", "in": "header" }],
        "get": { "parameters": [
            { "name": "q", "in": "query", "required": true, "explode": false },
            { "name": "deep", "in": "query", "style": "deepObject" },
        ] },
    } } }));
    let parameters = &api.operations[0].parameters;
    assert_eq!(parameters.len(), 2);
    assert!(parameters[0].required && parameters[0].style == Style::Comma);
    assert_eq!(parameters[1].style, Style::Deep);
}

#[test]
fn picks_json_first_and_the_lowest_success() {
    let api = api(json!({ "paths": { "/a": { "post": {
        "requestBody": { "content": { "text/plain": {}, "application/x+json; v=1": {} } },
        "responses": {
            "default": { "content": { "application/json": {} } },
            "204": {},
            "200": { "content": { "text/event-stream": {}, "application/json": {} } },
        },
    } } } }));
    let operation = &api.operations[0];
    assert_eq!(operation.body.as_ref().unwrap().kind, BodyKind::Json);
    assert_eq!(operation.reply.kind, ReplyKind::Json);
    assert!(operation.reply.can_stream);
}

#[test]
fn finds_the_server_and_the_credential() {
    let api = api(json!({
        "servers": [{ "url": "https://{at}.test/", "variables": { "at": { "default": "eu" } } }],
        "components": { "securitySchemes": {
            "user": { "type": "http", "scheme": "basic" },
            "token": { "type": "http", "scheme": "bearer" },
        } },
    }));
    assert_eq!(api.base_url.as_deref(), Some("https://eu.test"));
    assert_eq!(api.credentials.first().map(|one| &one.auth), Some(&Auth::Bearer));
}

#[test]
fn a_key_that_says_bearer_is_a_token() {
    let read = |about: &str| {
        let key = json!({ "type": "apiKey", "in": "header", "name": "authorization", "description": about });
        let api = api(json!({ "components": { "securitySchemes": { "key": key } } }));
        api.credentials.first().map(|one| one.auth.clone())
    };
    assert_eq!(read("Bearer Token authentication"), Some(Auth::Bearer));
    assert_eq!(read("Your key"), Some(Auth::Header("authorization".to_owned())));
}

#[test]
fn chooses_the_content_type_of_a_body() {
    let choose = |names: &[&str]| {
        let content: serde_json::Map<_, _> =
            names.iter().map(|name| ((*name).to_owned(), json!({}))).collect();
        let call = json!({ "requestBody": { "required": true, "content": content } });
        let api = api(json!({ "paths": { "/a": { "patch": call } } }));
        api.operations.first().and_then(|one| one.body.clone()).map(|body| body.content_type)
    };
    let patches = ["application/json-patch+json", "application/merge-patch+json"];
    assert_eq!(choose(&patches).as_deref(), Some("application/merge-patch+json"));
    assert_eq!(choose(&["*/*"]).as_deref(), Some("application/json"));
}

#[test]
fn reads_types() {
    let text = || Type::Text;
    for (schema, expected) in [
        (json!({ "type": "string", "nullable": true }), text().or_null()),
        (json!({ "type": ["null", "string"] }), text().or_null()),
        (json!({ "enum": ["a", null] }), Type::Literal(vec!["a".into()]).or_null()),
        (json!({ "items": { "type": "string" } }), Type::List(Box::new(text()))),
        (json!({ "additionalProperties": { "type": "string" } }), Type::Map(Box::new(text()))),
        (json!({ "allOf": [{ "$ref": "#/components/schemas/Pet" }] }), Type::Named("Pet".into())),
        (json!({ "oneOf": [{ "type": "string" }, {}] }), Type::Any),
        (json!({ "$ref": "#/components/schemas/Pet" }), Type::Named("Pet".into())),
    ] {
        assert_eq!(read(schema.clone()), expected, "{schema}");
    }
}

#[test]
fn all_of_joins_fields() {
    let schema = json!({
        "required": ["name"],
        "allOf": [
            { "$ref": "#/components/schemas/Pet" },
            { "properties": { "age": { "type": "integer" } } },
        ],
    });
    let field = |name: &str, required, ty| Field {
        name: name.to_owned(),
        required,
        description: String::new(),
        ty,
    };
    let fields = vec![field("name", true, Type::Text), field("age", false, Type::Int)];
    assert_eq!(read(schema), Type::Object(Object { fields }));
}

#[test]
fn endless_definitions_end() {
    assert_eq!(
        read(json!({ "allOf": [
        { "$ref": "#/components/schemas/Loop" }, { "type": "object" },
    ] })),
        Type::Named("Loop".into())
    );
}

/// An operation of a document in 2.0, with these things shared.
fn old(shared: Value, operation: Value) -> Api {
    let mut root = json!({
        "swagger": "2.0", "host": "a.test", "basePath": "/v1", "schemes": ["http", "https"],
        "consumes": ["application/json"], "produces": ["application/json"],
        "definitions": { "Pet": { "properties": { "name": { "type": "string", "x-nullable": true } } } },
        "paths": { "/pets/{id}": {
            "parameters": [{ "name": "id", "in": "path", "required": true, "type": "integer" }],
            "post": operation,
        } },
    });
    root.as_object_mut().unwrap().extend(shared.as_object().unwrap().clone());
    Api::new(Document::from_value(root).unwrap()).unwrap()
}

#[test]
fn reads_version_2() {
    let api = old(
        json!({
            "parameters": { "pet": { "name": "pet", "in": "body", "required": true, "schema": { "$ref": "#/definitions/Pet" } } },
            "responses": { "Pet": { "description": "", "schema": { "$ref": "#/definitions/Pet" } } },
            "securityDefinitions": { "login": {
                "type": "oauth2", "flow": "application", "tokenUrl": "https://a.test/token", "scopes": { "read": "" },
            } },
        }),
        json!({
            "parameters": [
                { "$ref": "#/parameters/pet" },
                { "name": "tags", "in": "query", "type": "array", "items": { "type": "string" } },
                { "name": "kinds", "in": "query", "type": "array", "collectionFormat": "multi" },
            ],
            "responses": { "200": { "$ref": "#/responses/Pet" } },
        }),
    );
    assert!(api.warnings.is_empty(), "{:?}", api.warnings);
    assert_eq!(api.base_url.as_deref(), Some("https://a.test/v1"));
    assert_eq!(api.oauth.as_ref().unwrap().token_url, "https://a.test/token");
    let operation = &api.operations[0];
    let styles: Vec<_> = operation.parameters.iter().map(|one| one.style).collect();
    assert_eq!(styles, [Style::Comma, Style::Comma, Style::Repeat]);
    let body = operation.body.as_ref().unwrap();
    assert!(body.required && body.kind == BodyKind::Json);
    let pet = Type::read(&api.document, &body.schema);
    assert_eq!(pet, Type::Named("Pet".into()));
    assert_eq!(Type::read(&api.document, &operation.reply.schema), pet);
    let name = api.document.component("Pet").unwrap().pointer("/properties/name").unwrap();
    assert_eq!(Type::read(&api.document, name), Type::Text.or_null());
}

#[test]
fn the_fields_of_version_2_are_a_form() {
    let field =
        |ty: &str| json!({ "name": "photo", "in": "formData", "required": true, "type": ty });
    for (ty, kind) in [("string", BodyKind::Form), ("file", BodyKind::Multipart)] {
        let api = old(json!({}), json!({ "parameters": [field(ty)] }));
        let body = api.operations[0].body.as_ref().unwrap();
        assert_eq!((body.kind, body.required), (kind, true));
        assert_eq!(api.operations[0].parameters.len(), 1);
    }
}

#[test]
fn an_api_that_is_signed_for_aws() {
    let scheme = json!({
        "type": "apiKey", "in": "header", "name": "Authorization",
        "x-amazon-apigateway-authtype": "awsSigv4",
    });
    let read = |host: &str| {
        let parameter = |name: &str| json!({ "name": name, "in": "header", "schema": {} });
        let root = json!({
            "openapi": "3.0.0",
            "servers": [
                { "url": format!("http://{host}") }, { "url": format!("https://{host}") },
            ],
            "components": { "securitySchemes": { "hmac": scheme } },
            "paths": { "/a": { "get": { "parameters": [
                parameter("X-Amz-Signature"), parameter("X-Amz-Target"),
            ] } } },
        });
        Api::new(Document::from_value(root).unwrap()).unwrap()
    };
    for (host, service) in [
        ("email.eu-west-1.amazonaws.com", "ses"),
        ("box.s3.dualstack.eu-west-1.amazonaws.com", "s3"),
        ("iam.amazonaws.com", "iam"),
        ("api.shop.test", "execute-api"),
    ] {
        let api = read(host);
        assert_eq!(api.credentials[0].auth, Auth::Aws(service.to_owned()));
        assert_eq!(api.base_url, Some(format!("https://{host}")));
        // The rest of them are written by the signature.
        assert_eq!(api.operations[0].parameters.len(), 1);
    }
}
