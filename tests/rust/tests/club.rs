//! An API where a person logs in with a browser, and with groups inside groups.

use std::sync::{Arc, Mutex};

use club::{BrowserLogin, Club, params, reqwest::Url};
use contract::{Reply, Server, reply};
use serde_json::json;

fn token(name: &str, life: u32, refresh: Option<&str>) -> Reply {
    let answer = json!({ "access_token": name, "expires_in": life, "refresh_token": refresh });
    reply(200, answer)
}

/// The API and its server of tokens.
async fn server(tokens: Vec<Reply>) -> Server {
    let tokens = Mutex::new(tokens.into_iter());
    Server::start(move |request| match request.path() {
        "/token" => tokens.lock().unwrap().next().unwrap(),
        _ => reply(200, "[]"),
    })
    .await
}

fn value(page: &Url, name: &str) -> String {
    let mut pairs = page.query_pairs();
    let found = pairs.find(|(key, _)| key == name);
    found.map_or(String::new(), |(_, value)| value.into_owned())
}

/// Opens the page and answers it, as a browser would.
fn answered(login: BrowserLogin, given: &'static str) -> (BrowserLogin, Arc<Mutex<Option<Url>>>) {
    let seen = Arc::new(Mutex::new(None));
    let page = seen.clone();
    let login = login.open_page(move |address| {
        *page.lock().unwrap() = Some(address.clone());
        let back = value(address, "redirect_uri");
        let state = value(address, "state");
        tokio::spawn(async move {
            // A page that guesses the port does not know the state.
            let stolen = format!("{back}?code=evil&state=guess");
            let stolen = club::reqwest::get(stolen).await.unwrap();
            assert_eq!(stolen.status(), 404);
            let good = format!("{back}?{given}&state={state}");
            club::reqwest::get(good).await.unwrap();
        });
    });
    (login, seen)
}

fn login(server: &Server) -> BrowserLogin {
    Club::browser_login().client_id("me").base_url(&server.url)
}

#[tokio::test]
async fn a_person_logs_in_and_the_token_is_renewed() {
    let tokens = vec![token("one", 1, Some("again")), token("two", 3600, None)];
    let server = server(tokens).await;
    let login = login(&server).scopes("read").param("audience", "x");
    let (login, page) = answered(login, "code=yes");
    let session = login.ask().await.unwrap();
    let page = page.lock().unwrap().take().unwrap();
    assert_eq!(page.path(), "/authorize");
    let sent = ["theme", "scope", "audience", "client_id"].map(|name| value(&page, name));
    assert_eq!(sent, ["dark", "read", "x", "me"]);

    // The first token ends in a second.
    tokio::time::sleep(std::time::Duration::from_millis(1010)).await;
    let client = Club::builder().base_url(&server.url);
    let client = client.token_from(session.source()).build().unwrap();
    for _ in 0..2 {
        client.chat().completions().list().await.unwrap();
    }
    let seen = server.seen();
    assert!(seen[0].text().contains("code=yes&"), "{}", seen[0].text());
    let refresh = "grant_type=refresh_token&refresh_token=again&client_id=me";
    assert_eq!(seen[1].text(), refresh);
    assert_eq!(seen[3].header("authorization"), Some("Bearer two"));
    assert_eq!(seen.len(), 4);
    assert_eq!(session.refresh_token().await.as_deref(), Some("again"));
}

#[tokio::test]
async fn an_earlier_session_needs_no_browser() {
    let tokens = vec![reply(401, "{}"), token("two", 3600, Some("next"))];
    let server = server(tokens).await;
    let login = login(&server).client_secret("mine").refresh_token("old");
    let session = login.open_page(|_| panic!("the browser"));
    let session = session.ask().await.unwrap();
    assert_eq!(session.token().await.unwrap(), "two");
    assert_eq!(session.refresh_token().await.as_deref(), Some("next"));
    // First in the header, and then in the body.
    let seen = server.seen();
    assert!(seen[0].header("authorization").is_some());
    assert!(seen[1].text().contains("client_secret=mine"));
}

#[tokio::test]
async fn a_login_may_fail() {
    let server = server(Vec::new()).await;
    let (no, _) = answered(login(&server), "error=no&error_description=not+today");
    let error = no.ask().await.unwrap_err();
    assert!(error.to_string().contains("refused: not today"), "{error}");
    let clear = login(&server).base_url("http://club.test");
    let error = clear.ask().await.unwrap_err();
    assert!(error.to_string().contains("over https"), "{error}");
    let nobody = Club::browser_login().client_id("");
    assert!(nobody.ask().await.is_err());
}

#[tokio::test]
async fn a_group_may_have_others() {
    let server = Server::start(|_| reply(200, r#"{"text":"hi"}"#)).await;
    let client = Club::builder().base_url(&server.url).token("t");
    let client = client.build().unwrap();
    // The group in between is gone before the call is made.
    let completions = client.chat().completions();
    let message = params::ChatCompletionsCreate::new("hi");
    let answer = completions.create(message).await.unwrap();
    assert_eq!(answer.text, "hi");
    client
        .admin()
        .staff()
        .people()
        .roles_()
        .list("1")
        .await
        .unwrap_err();
    assert_eq!(server.seen()[1].path(), "/people/1/roles");
}
