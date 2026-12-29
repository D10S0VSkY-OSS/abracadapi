//! A document that tries to put its own code in the SDK.

use contract::{Server, reply};
use evil::{Evil, params::EvilXSelf};
use serde_json::json;

#[tokio::test]
async fn the_text_of_the_document_stays_as_text() {
    let body = json!({ "+1": 3, "-1": 4, "__init__": "a", "日本": "b", "x: int = evil()\n": "\\" });
    let server = Server::start(move |_| reply(200, &body)).await;
    let client = Evil::builder().base_url(&server.url).build().unwrap();
    let params = EvilXSelf {
        id: Some("4".into()),
        call: Some("5".into()),
        ..Default::default()
    };
    // The credential of this document has a name that no header can have, but there is none.
    let answer = client.evil().x_self("1", "2", "3", params).await.unwrap();
    let seen = server.seen();
    assert_eq!(seen[0].path(), "/a/1/2/3/%22%7Bevil()%7D%5C");
    assert_eq!(seen[0].query(), "call=5");
    assert_eq!(seen[0].json(), json!({ "id": "4" }));
    assert_eq!((answer.plus_1, answer.minus_1), (Some(3), Some(4)));
    assert_eq!(answer.n_.as_deref(), Some("b"));
    assert_eq!(serde_json::to_value(&answer).unwrap()["__init__"], "a");
}

#[tokio::test]
async fn a_name_that_no_header_can_have_is_an_error() {
    let builder = Evil::builder().base_url("http://localhost:1");
    let client = builder.token("secret").build().unwrap();
    let params = Default::default();
    let error = client.evil().x_self("1", "2", "3", params).await;
    let error = error.unwrap_err().to_string();
    assert!(
        error.contains("header") && !error.contains("secret"),
        "{error}"
    );
}
