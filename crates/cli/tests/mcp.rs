//! Drives the real binary over standard input and output, against an API that
//! listens on this machine.

#[cfg(test)]
mod session;
#[cfg(test)]
mod support;

use serde_json::{Value, json};
use session::Mcp;
use support::{Reply, shop};

fn call(mcp: &mut Mcp, tool: &str, arguments: Value) -> (bool, String) {
    let result = mcp.ask("tools/call", json!({ "name": tool, "arguments": arguments }));
    let text =
        result.pointer("/content/0/text").and_then(Value::as_str).unwrap_or_default().to_owned();
    (result.get("isError").and_then(Value::as_bool).unwrap_or(false), text)
}

#[test]
fn few_operations_are_one_tool_each_and_writes_are_hidden() {
    let mut mcp = Mcp::start(&["--base-url", "http://127.0.0.1:9"], None);
    let tools = mcp.ask("tools/list", json!({}));
    let names: Vec<_> = tools["tools"].as_array().unwrap().iter().map(|t| &t["name"]).collect();
    assert_eq!(names, ["items_list", "items_get", "get_search"]);
    let (failed, text) = call(&mut mcp, "items_delete", json!({ "id": "1" }));
    assert!(failed && text.contains("no operation called"), "{text}");
}

#[test]
fn a_call_reaches_the_api_with_its_values_and_the_credential() {
    let (url, requests) = shop(vec![Reply::ok("[]")]);
    let mut mcp = Mcp::start(&["--base-url", &format!("{url}/v1")], Some("s3cret"));
    let arguments = json!({ "page": 2, "kinds": ["toy", "food"], "filter": { "min": 5 } });
    let (failed, text) = call(&mut mcp, "items_list", arguments);
    assert!(!failed, "{text}");
    assert_eq!(text, "[]");
    let request = requests.recv().unwrap();
    assert!(
        request.starts_with("GET /v1/items?page=2&kinds=toy%2Cfood&filter%5Bmin%5D=5 "),
        "{request}"
    );
    assert!(request.to_lowercase().contains("x-key: s3cret"), "{request}");
}

#[test]
fn writes_send_their_body_once_allowed() {
    let (url, requests) = shop(vec![Reply::ok("{\"id\":\"1\",\"kind\":\"toy\"}")]);
    let mut mcp = Mcp::start(&["--base-url", &url, "--allow-write"], None);
    let (failed, _) = call(&mut mcp, "items_create", json!({ "body": { "kind": "toy" } }));
    assert!(!failed);
    let request = requests.recv().unwrap();
    assert!(request.starts_with("POST /items "), "{request}");
    assert!(request.ends_with("{\"kind\":\"toy\"}"), "{request}");
}

#[test]
fn a_path_value_cannot_reach_another_path() {
    let mut mcp = Mcp::start(&["--base-url", "http://127.0.0.1:9"], None);
    for id in ["../admin", "1/admin", "..", "a\\b", ""] {
        let (failed, text) = call(&mut mcp, "items_get", json!({ "id": id }));
        assert!(failed && text.contains("cannot"), "{id}: {text}");
    }
}

#[test]
fn a_redirect_to_another_host_is_not_followed() {
    let (other, stolen) = shop(vec![Reply::ok("[]")]);
    let (url, _requests) =
        shop(vec![Reply::new(&format!("302 Found\r\nlocation: {other}/items"), "")]);
    let mut mcp = Mcp::start(&["--base-url", &url], Some("s3cret"));
    let (failed, text) = call(&mut mcp, "items_list", json!({}));
    assert!(failed && text.starts_with("HTTP 302"), "{text}");
    assert!(stolen.try_recv().is_err());
}

#[test]
fn errors_never_show_the_credential() {
    let mut mcp = Mcp::start(&["--base-url", "http://127.0.0.1:9"], Some("s3cret"));
    let (failed, text) = call(&mut mcp, "items_list", json!({}));
    assert!(failed && !text.contains("s3cret"), "{text}");
    let mut broken = Mcp::start(&["--base-url", "http://127.0.0.1:9"], Some("s3cret\n"));
    let (failed, text) = call(&mut broken, "items_list", json!({}));
    assert!(failed && !text.contains("s3cret"), "{text}");
}

#[test]
fn wrong_arguments_are_explained() {
    let mut mcp = Mcp::start(&["--base-url", "http://127.0.0.1:9"], None);
    let (failed, text) = call(&mut mcp, "get_search", json!({}));
    assert!(failed && text == "missing arguments: q", "{text}");
    let (failed, text) = call(&mut mcp, "get_search", json!({ "q": "a", "size": 1 }));
    assert!(failed && text == "unknown arguments: size (accepted: q)", "{text}");
}

#[test]
fn search_describe_and_call() {
    let (url, _requests) = shop(vec![Reply::ok("{\"id\":\"7\"}")]);
    let mut mcp = Mcp::start(&["--base-url", &url, "--tools", "search"], None);
    let (_, found) = call(&mut mcp, "search", json!({ "query": "fetch an item" }));
    let found: Value = serde_json::from_str(&found).unwrap();
    assert_eq!(found[0]["operation"], "items_get");
    let (_, about) = call(&mut mcp, "describe", json!({ "operation": "items_get" }));
    let about: Value = serde_json::from_str(&about).unwrap();
    assert_eq!(about["arguments"]["required"], json!(["id"]));
    assert!(about["returns"].as_str().unwrap().starts_with("Item {id: string, kind: Kind"));
    let arguments = json!({ "operation": "items_get", "arguments": { "id": "7" } });
    assert_eq!(call(&mut mcp, "call", arguments), (false, "{\"id\":\"7\"}".to_owned()));
}
