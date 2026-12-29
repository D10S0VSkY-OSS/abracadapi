//! Shapes that are hard to write in Rust.

use contract::{Request, Server, reply};
use serde_json::json;
use zoo::{
    File, Zoo,
    models::{self, Animal, Sort},
    params::{
        self, AnimalsNew, AnimalsNewRequired, AnimalsPatch, PlacesCopy, PlacesMove, ResourcesClone,
    },
};

async fn serve(body: impl ToString) -> (Server, Zoo) {
    let body = body.to_string();
    let server = Server::start(move |_: &Request| reply(200, &body)).await;
    let client = Zoo::builder(&server.url).token("t").build().unwrap();
    (server, client)
}

#[tokio::test]
async fn an_option_is_told_by_its_words() {
    let all = json!([
        { "kind": "dog", "friend": { "kind": "cat", "lives": 7 } },
        { "kind": "cat" },
        "a name",
        { "kind": "fox" },
    ]);
    let (_server, client) = serve(all).await;
    let animals = client.animals().list().await.unwrap();
    let Animal::Dog(dog) = &animals[0] else {
        panic!()
    };
    assert!(matches!(dog.friend, Some(Animal::Cat(_))));
    assert!(matches!(animals[1], Animal::Cat(_)));
    assert_eq!(animals[2], Animal::Text("a name".into()));
    assert_eq!(animals[3], Animal::Unlisted(json!({ "kind": "fox" })));
}

#[tokio::test]
async fn the_option_that_asks_for_more_is_tried_first() {
    let (_server, client) = serve(json!({ "name": "a", "age": 1 })).await;
    let result = client.animals().result().await.unwrap();
    assert!(matches!(result, models::Result2::Strict(_)));
    let (_server, client) = serve(json!({ "name": "a" })).await;
    let result = client.animals().result().await.unwrap();
    assert!(matches!(result, models::Result2::Plain(_)));
}

#[tokio::test]
async fn recursion_and_names_that_rust_keeps() {
    let body = json!({
        "type": "ASC", "Type": "t", "extra": "e", "nest": [[], [[]]], "loop": 1, "maybe": null,
        "left": { "right": { "left": {}, "all": [{}] } }, "size": 3,
    });
    let (_server, client) = serve(&body).await;
    let mut option = client.animals().option().await.unwrap();
    assert_eq!(option.type_, Some(Sort::Asc2));
    assert_eq!(option.extra_.as_deref(), Some("e"));
    assert!(option.left.take().unwrap().right.unwrap().left.is_some());
    assert!(option.extra.is_empty() && option.maybe.is_none());
}

#[tokio::test]
async fn a_word_that_never_changes_is_already_there() {
    let (server, client) = serve("\"ok\"").await;
    let body = params::Animal::Dog(Box::default());
    client.animals().create(body).await.unwrap();
    let required = AnimalsNewRequired {
        a: "1".into(),
        b: "2".into(),
        c: "3".into(),
        d: "4".into(),
        e: "5".into(),
        f: "6".into(),
        g: "7".into(),
        h: None,
    };
    let text = client
        .animals()
        .new_(AnimalsNew::new(required))
        .await
        .unwrap();
    assert_eq!(text, "\"ok\"");
    let seen = server.seen();
    assert_eq!(seen[0].json(), json!({ "kind": "dog" }));
    let all = json!({
        "a": "1", "b": "2", "c": "3", "d": "4", "e": "5", "f": "6", "g": "7", "h": null, "kind": "big",
    });
    assert_eq!(seen[1].json(), all);
    assert_eq!(seen[1].header("authorization"), Some("Bearer t"));
}

#[tokio::test]
async fn a_body_that_may_be_left_out() {
    let (server, client) = serve("raw").await;
    let patch = async |params| client.animals().patch(params).await.unwrap();
    assert_eq!(patch(AnimalsPatch::default()).await, b"raw");
    let name = Some("a".into());
    patch(AnimalsPatch { name }).await;
    let seen = server.seen();
    assert_eq!(
        (seen[0].text().as_str(), seen[0].header("content-type")),
        ("", None)
    );
    assert_eq!(
        seen[1].header("content-type"),
        Some("application/merge-patch+json")
    );
    client.type_().raw(*b"PNG").await.unwrap();
    assert_eq!(server.seen()[2].header("content-type"), Some("image/png"));
}

#[tokio::test]
async fn files_headers_cookies_and_a_long_path() {
    let (server, client) = serve("").await;
    let file = |name: &str| File::new(name, "x");
    let list = vec!["x".into(), "y".into()];
    let params = ResourcesClone {
        seen: Some(true),
        many: Some(vec![file("1"), file("2")]),
        either: Some(vec![file("3")]),
        tags: Some(vec!["t".into()]),
        ..ResourcesClone::new("a", "b", 3, Sort::Asc, "e", list, "trace")
    };
    client.resources_().clone_(params).await.unwrap();
    let seen = server.seen();
    assert_eq!(seen[0].target, "/files/a/b/3/asc/e/x%2Cy");
    assert_eq!(seen[0].header("x-trace"), Some("trace"));
    assert_eq!(seen[0].header("cookie"), Some("seen=true"));
    let text = seen[0].text();
    assert_eq!(text.matches("name=\"many\"; filename=").count(), 2);
    assert!(text.contains("name=\"either\"; filename=\"3\"") && text.contains("name=\"tags[]\""));
}

#[tokio::test]
async fn an_object_that_two_operations_take_is_one_type() {
    let (server, client) = serve(json!({ "point": { "x": 1 } })).await;
    let place = client.places().get("a").await.unwrap();
    let moved = PlacesMove::new(Default::default(), "slowly");
    client
        .places()
        .copy("b", PlacesCopy::new(moved.point.clone()))
        .await
        .unwrap();
    let mut point = client.places().move_("a", moved).await.unwrap().point;
    assert_eq!(point.take(), place.point);
    assert_eq!(server.seen()[1].json(), json!({ "point": {} }));
}
