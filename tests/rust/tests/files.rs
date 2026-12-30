//! An API of AWS, which takes a signature in each request. The signature itself is compared
//! with that of the library of AWS in `crates/call`.

use contract::{Server, reply};
use files::{File, Files, params};
use serde_json::json;

#[tokio::test]
async fn each_request_is_signed() {
    let server = Server::start(|_| reply(200, json!({ "name": "a" }))).await;
    let client = Files::builder().base_url(&server.url);
    let client = client
        .token_from(|| async { Ok("me:key:session".to_owned()) })
        .build();
    let client = client.unwrap();
    client.files().read("box", "a b").await.unwrap();
    let seen = server.seen();
    let call = seen.first().unwrap();
    assert_eq!(call.target, "/box/a%20b");
    let day = &call.header("x-amz-date").unwrap()[..8];
    let start = format!("AWS4-HMAC-SHA256 Credential=me/{day}/");
    let signature = call.header("authorization").unwrap();
    assert!(signature.starts_with(&start), "{signature}");
    assert!(signature.contains("/s3/aws4_request"), "{signature}");
    assert_eq!(call.header("x-amz-security-token"), Some("session"));
}

#[tokio::test]
async fn a_credential_without_its_secret_is_an_error() {
    let client = Files::builder().token("alone").build().unwrap();
    let error = client.files().read("box", "a").await.unwrap_err();
    assert!(error.to_string().contains("KEY_ID:SECRET"), "{error}");
}

/// AWS wants the hash of the whole body, so a form is written before it is sent.
#[tokio::test]
async fn a_form_is_signed_too() {
    let server = Server::start(|_| reply(200, "")).await;
    let client = Files::builder().base_url(&server.url).token("me:key");
    let client = client.build().unwrap();
    let photo = File::new("a.png", [0, 255, 10]);
    let params = params::PhotosSend::new(photo);
    client.photos().send("box", params).await.unwrap();
    let seen = server.seen();
    let call = seen.first().unwrap();
    let kind = call.header("content-type").unwrap();
    assert!(kind.starts_with("multipart/form-data; boundary="), "{kind}");
    let signature = call.header("authorization").unwrap();
    assert!(signature.contains("content-type;host;x-amz-content-sha256"));
    let part = b"filename=\"a.png\"\r\n";
    assert!(call.body.windows(part.len()).any(|bytes| bytes == part));
    let length = call.body.len().to_string();
    assert_eq!(call.header("content-length"), Some(length.as_str()));
}
