//! The generated SDK of the test shop, against a server on this machine.

use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

use contract::{Reply, Request, Server, reply};
use serde_json::{Value, json};
use shop::{
    Error, File, Shop,
    http::{Call, Method, Style},
    models::{Item, Kind},
    params::{ChatAsk, ItemsCreate, ItemsList, ItemsListFilter, ItemsUploadPhoto, NewItem},
    reqwest, with_response,
};

fn toy(id: &str) -> Value {
    json!({ "id": id, "kind": "toy", "class": "a", "created_at": "2026-01-02T03:04:05Z" })
}

fn shop(server: &Server) -> Shop {
    let builder = Shop::builder().token("secret");
    builder
        .base_url(format!("{}/v1/", server.url))
        .build()
        .unwrap()
}

async fn serve(answer: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> (Server, Shop) {
    let server = Server::start(answer).await;
    let client = shop(&server);
    (server, client)
}

#[tokio::test]
async fn a_call_carries_its_values_and_the_credential() {
    let (server, client) = serve(|_| reply(200, json!([toy("1")]))).await;
    let params = ItemsList {
        page: Some(2),
        kinds: Some(vec![Kind::Toy, Kind::Food]),
        filter: Some(ItemsListFilter { min: Some(3) }),
    };
    let page = client.items().list(params).await.unwrap();
    let seen = server.seen();
    assert_eq!(seen[0].path(), "/v1/items");
    assert_eq!(seen[0].query(), "page=2&kinds=toy%2Cfood&filter%5Bmin%5D=3");
    assert_eq!(seen[0].header("x-key"), Some("secret"));
    assert_eq!(seen[0].header("user-agent"), Some("shop/1.0.0"));
    assert_eq!(page.items[0].class.as_deref(), Some("a"));
    assert!(!page.has_next_page());
}

#[tokio::test]
async fn what_was_not_given_is_not_sent_and_some_none_is_null() {
    let (server, client) = serve(|_| reply(201, toy("1"))).await;
    let create = async |params| client.items().create(params).await.unwrap();
    create(ItemsCreate::new(Kind::Toy)).await;
    create(ItemsCreate {
        price: Some(None),
        class: Some("b".into()),
        parts: Some(vec![NewItem::new(Kind::Food)]),
        ..ItemsCreate::new(Kind::Toy)
    })
    .await;
    let seen = server.seen();
    assert_eq!(seen[0].json(), json!({ "kind": "toy" }));
    let parts = json!([{ "kind": "food" }]);
    let all = json!({ "kind": "toy", "price": null, "class": "b", "parts": parts });
    assert_eq!(seen[1].json(), all);
    assert_eq!(seen[1].header("content-type"), Some("application/json"));
}

#[tokio::test]
async fn values_and_fields_outside_the_document_are_kept() {
    let body = json!({ "id": "1", "kind": "new", "more": 1, "parent": toy("0") });
    let (_server, client) = serve(move |_| reply(200, &body)).await;
    let item: Item = client.items().get("1").await.unwrap();
    assert_eq!(item.kind, Kind::Unlisted("new".into()));
    assert_eq!(item.extra["more"], 1);
    assert_eq!(item.parent.unwrap().id, "0");
}

#[tokio::test]
async fn a_path_value_cannot_change_the_operation() {
    let (server, client) = serve(|_| reply(200, toy("1"))).await;
    client.items().get("a/../b?c#d%2e").await.unwrap();
    assert_eq!(server.seen()[0].target, "/v1/items/a%2F..%2Fb%3Fc%23d%252e");
    for wrong in ["", ".", ".."] {
        let error = client.items().get(wrong).await.unwrap_err();
        assert!(matches!(error, Error::Invalid(_)));
    }
    assert_eq!(server.seen().len(), 1);
}

#[tokio::test]
async fn pages_follow_the_link_only_on_the_same_host() {
    let (server, client) = serve(|request| {
        let link = match request.query() {
            "page=1" => "</v1/items?page=9>; rel=\"last\", </v1/items?page=2>; rel=\"next\"",
            _ => "<http://evil.test/items?page=3>; rel=\"next\"",
        };
        let id = request.query().trim_start_matches("page=");
        reply(200, json!([toy(id)])).with("link", link)
    })
    .await;
    let params = ItemsList {
        page: Some(1),
        ..Default::default()
    };
    let mut page = client.items().list(params).await.unwrap();
    let mut found = Vec::new();
    while let Some(item) = page.next().await {
        found.push(item.unwrap().id);
    }
    assert_eq!(found, ["1", "2"]);
    let keys = server
        .seen()
        .iter()
        .all(|one| one.header("x-key") == Some("secret"));
    assert!(keys);
}

#[tokio::test]
async fn pages_that_start_after_the_last_id() {
    let (server, client) = serve(|request| {
        let is_first = !request.query().contains("starting_after");
        let ids = if is_first { ["1", "2"] } else { ["3", "4"] };
        reply(200, json!({ "data": ids.map(toy), "has_more": is_first }))
    })
    .await;
    let mut call = Call::new(Method::GET, "/items");
    call.query("limit", &2, Style::Repeat).unwrap();
    let mut page = client
        .http()
        .cursor::<Item>(call, "starting_after")
        .await
        .unwrap();
    assert_eq!(page.items.len(), 2);
    let mut found = Vec::new();
    while let Some(item) = page.next().await {
        found.push(item.unwrap().id);
    }
    assert_eq!(found, ["1", "2", "3", "4"]);
    assert_eq!(server.seen()[1].query(), "limit=2&starting_after=2");
}

#[tokio::test]
async fn a_redirect_is_followed_only_on_the_same_host() {
    let (server, client) = serve(|request| match request.path() {
        "/v1/items/near" => reply(302, "").with("location", "/v1/items/1"),
        "/v1/items/far" => reply(302, "").with("location", "http://localhost:9/"),
        _ => reply(200, toy("1")),
    })
    .await;
    assert_eq!(client.items().get("near").await.unwrap().id, "1");
    let error = client.items().get("far").await.unwrap_err();
    assert_eq!(error.status().map(|status| status.as_u16()), Some(302));
    assert_eq!(server.seen().len(), 3);
}

#[tokio::test]
async fn only_safe_calls_are_repeated() {
    let (server, client) = serve(|_| reply(503, "").with("retry-after", "0")).await;
    assert!(client.items().get("1").await.unwrap_err().is_server_error());
    let create = client.items().create(ItemsCreate::new(Kind::Toy)).await;
    assert!(create.unwrap_err().is_server_error());
    let methods: Vec<String> = server.seen().into_iter().map(|one| one.method).collect();
    assert_eq!(methods, ["GET", "GET", "GET", "POST"]);
}

#[tokio::test]
async fn a_call_with_a_key_is_repeated_with_the_same_one() {
    let (server, _) = serve(|_| reply(503, "").with("retry-after", "0")).await;
    let builder = Shop::builder().token("secret").max_retries(1);
    let builder = builder.idempotency_header("Idempotency-Key");
    let client = builder.base_url(&server.url).build().unwrap();
    let photo = || ItemsUploadPhoto::new(File::new("a.png", *b"PNG"));
    let mine = ItemsUploadPhoto {
        idempotency_key: Some("mine".into()),
        ..photo()
    };
    for params in [photo(), photo(), mine] {
        client.items().upload_photo("1", params).await.unwrap_err();
    }
    let create = client.items().create(ItemsCreate::new(Kind::Toy)).await;
    create.unwrap_err();
    let seen = server.seen();
    let keys: Vec<_> = seen
        .iter()
        .map(|one| one.header("idempotency-key"))
        .collect();
    assert_eq!(keys.len(), 8);
    assert_eq!(keys[0].map(str::len), Some(36));
    assert_eq!(keys[0], keys[1]);
    assert_ne!(keys[0], keys[2]);
    assert_eq!(keys[4..6], [Some("mine"); 2]);
    assert_eq!(keys[6].map(str::len), Some(36));
    assert_eq!(keys[6], keys[7]);
}

#[tokio::test]
async fn the_original_response_is_there() {
    let (_server, client) = serve(|request| match request.path() {
        "/v1/items/1" => reply(200, toy("1")).with("x-id", "7"),
        _ => reply(404, ""),
    })
    .await;
    let (item, head) = with_response(client.items().get("1")).await;
    assert_eq!(item.unwrap().id, "1");
    assert_eq!(head.unwrap().headers["x-id"], "7");
    let (item, head) = with_response(client.items().get("2")).await;
    assert!(item.unwrap_err().is_not_found());
    assert_eq!(head.unwrap().status, 404);
}

#[tokio::test]
async fn a_call_refused_with_429_is_repeated_when_the_server_says() {
    let count = AtomicUsize::new(0);
    let (_server, client) = serve(move |_| match count.fetch_add(1, Ordering::Relaxed) {
        0 => reply(429, "").with("retry-after", "0.2"),
        1 => reply(201, toy("1")),
        _ => reply(429, "").with("retry-after", "3600"),
    })
    .await;
    let start = Instant::now();
    let create = async || client.items().create(ItemsCreate::new(Kind::Toy)).await;
    create().await.unwrap();
    assert!(start.elapsed() >= Duration::from_millis(200));
    // One hour is too long to wait for it.
    assert!(create().await.unwrap_err().is_too_many_requests());
}

#[tokio::test]
async fn errors() {
    let builder = Shop::builder().token("secret").max_retries(0);
    let client = builder.base_url("http://127.0.0.1:1").build().unwrap();
    let error = client.items().get("1").await.unwrap_err();
    assert!(matches!(error, Error::Connection(_)));
    assert!(
        error.to_string().to_lowercase().contains("refused"),
        "{error}"
    );
    assert!(!format!("{error:?} {client:?}").contains("secret"));

    let (_server, client) = serve(|request| match request.path() {
        "/v1/items/1" => reply(404, json!({ "why": "gone" })),
        _ => reply(200, "hello"),
    })
    .await;
    let error = client.items().get("1").await.unwrap_err();
    assert!(error.is_not_found());
    let Error::Api(error) = error else { panic!() };
    assert_eq!(error.body, json!({ "why": "gone" }));
    let error = client.items().get("2").await.unwrap_err();
    assert!(matches!(error, Error::Reply { body, .. } if body == "hello"));

    let wrong = Shop::builder().token("sec\nret").build().unwrap();
    let error = wrong.items().get("1").await.unwrap_err();
    assert!(!format!("{error} {error:?}").contains("sec"));
}

#[tokio::test]
async fn a_file_and_its_fields() {
    let (server, client) = serve(|_| reply(204, "")).await;
    let params = ItemsUploadPhoto {
        note: Some("ñ".into()),
        ..ItemsUploadPhoto::new(File::new("a.png", *b"PNG"))
    };
    client.items().upload_photo("1", params).await.unwrap();
    let sent = server.seen()[0].text();
    assert!(
        sent.contains("name=\"file\"; filename=\"a.png\"\r\n"),
        "{sent}"
    );
    assert!(sent.contains("\r\n\r\nPNG\r\n"));
    assert!(sent.contains("name=\"note\"\r\n\r\nñ\r\n"), "{sent}");
}

#[tokio::test]
async fn bodies_with_other_types() {
    let (server, client) = serve(|_| reply(204, "")).await;
    let mut form = Call::new(Method::POST, "/form");
    let body = json!({ "a": [1, { "b": null }], "c": "x y" });
    form.form(&body).unwrap();
    client.http().nothing(form).await.unwrap();
    let mut patch = Call::new(Method::PATCH, "/patch");
    patch
        .json_as("application/merge-patch+json", &json!({ "a": null }))
        .unwrap();
    client.http().nothing(patch).await.unwrap();
    let seen = server.seen();
    assert_eq!(seen[0].text(), "a%5B%5D=1&a%5B1%5D%5Bb%5D=&c=x%20y");
    assert_eq!(
        seen[1].header("content-type"),
        Some("application/merge-patch+json")
    );
    assert_eq!(seen[1].text(), "{\"a\":null}");
}

#[tokio::test]
async fn events_arrive_one_by_one() {
    let text = "data: {\"word\":\ndata: \"a\"}\n\n: ping\r\n\r\ndata: {\"word\": \"b\"}\r\n\r\ndata: [DONE]\n\n";
    let (_server, client) = serve(move |_| reply(200, text)).await;
    let mut events = client.chat().ask(ChatAsk::new("hi")).await.unwrap();
    let mut words = Vec::new();
    while let Some(event) = events.next().await {
        words.push(event.unwrap().word.unwrap());
    }
    assert_eq!(words, ["a", "b"]);
    assert!(events.next().await.is_none());
}

#[tokio::test]
async fn a_loose_reply_and_an_own_http_client() {
    let (server, _) = serve(|_| reply(200, json!({ "a": 1 }))).await;
    let http = reqwest::Client::builder().no_proxy();
    let builder = Shop::builder().http_client(http).base_url(&server.url);
    let client = builder.header("x-team", "one").build().unwrap();
    let found: BTreeMap<String, Value> = client
        .search()
        .get(shop::params::SearchGet::new("x"))
        .await
        .unwrap();
    assert_eq!(found["a"], 1);
    assert_eq!(server.seen()[0].header("x-team"), Some("one"));
}

#[test]
fn clients_and_calls_can_go_to_other_threads() {
    fn can_go<T: Send>(_: &T) {}
    fn can_be_shared<T: Clone + Send + Sync>(_: &T) {}
    let client = Shop::builder().build().unwrap();
    can_be_shared(&client);
    can_go(&client.items().list(Default::default()));
    can_go(&client.chat().ask(ChatAsk::new("hi")));
}
