//! Credentials: several at once, tokens that change and OAuth.

use std::{
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use bank::{Bank, BankBuilder, Error};
use contract::{Reply, Request, Server, reply};
use serde_json::json;

/// Gives tokens t1, t2... and refuses those that it was told to forget.
struct Api {
    server: Server,
    forgotten: Arc<Mutex<Vec<&'static str>>>,
    only_body: Arc<AtomicBool>,
}

impl Api {
    async fn new(life: u32) -> Self {
        let forgotten = Arc::new(Mutex::new(Vec::new()));
        let only_body = Arc::new(AtomicBool::new(false));
        let given = AtomicUsize::new(0);
        let (forget, body) = (Arc::clone(&forgotten), Arc::clone(&only_body));
        let answer = move |request: &Request| -> Reply {
            let header = request.header("authorization").unwrap_or_default();
            if request.path() != "/oauth/token" {
                let is_known = !forget.lock().unwrap().contains(&header);
                let rates = request.path().ends_with("/rates");
                let body = if rates {
                    json!([1.5])
                } else {
                    json!({ "name": "Ada" })
                };
                return reply(if is_known { 200 } else { 401 }, body);
            }
            if body.load(Ordering::Relaxed) && !header.is_empty() {
                return reply(401, json!({ "error": "invalid_client" }));
            }
            let token = format!("t{}", given.fetch_add(1, Ordering::Relaxed) + 1);
            reply(200, json!({ "access_token": token, "expires_in": life }))
        };
        let server = Server::start(answer).await;
        Self {
            server,
            forgotten,
            only_body,
        }
    }

    fn builder(&self) -> BankBuilder {
        Bank::builder().base_url(format!("{}/v2", self.server.url))
    }

    fn with_client_id(&self) -> Bank {
        let builder = self.builder().client_id("me").client_secret("s3cret");
        builder.scopes("read").build().unwrap()
    }

    fn pick(&self, is_token: bool) -> Vec<Request> {
        let all = self.server.seen().into_iter();
        all.filter(|one| (one.path() == "/oauth/token") == is_token)
            .collect()
    }

    fn sent(&self) -> Vec<String> {
        let calls = self.pick(false).into_iter();
        calls
            .map(|one| one.header("authorization").unwrap_or_default().to_owned())
            .collect()
    }
}

#[tokio::test]
async fn a_client_id_is_changed_for_a_token_once() {
    let api = Api::new(3600).await;
    let client = api.with_client_id();
    client.accounts().get_me().await.unwrap();
    client.accounts().get_me().await.unwrap();
    assert_eq!(api.sent(), ["Bearer t1", "Bearer t1"]);
    let asked = api.pick(true);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].text(), "grant_type=client_credentials&scope=read");
    assert_eq!(asked[0].header("authorization"), Some("Basic bWU6czNjcmV0"));
}

#[tokio::test]
async fn a_server_that_only_takes_the_secret_in_the_body() {
    let api = Api::new(3600).await;
    api.only_body.store(true, Ordering::Relaxed);
    api.with_client_id().accounts().get_me().await.unwrap();
    let asked = api.pick(true);
    assert!(
        asked[1]
            .text()
            .ends_with("&client_id=me&client_secret=s3cret")
    );
    assert_eq!(api.sent(), ["Bearer t1"]);
}

#[tokio::test]
async fn a_forgotten_token_is_asked_for_again_only_once() {
    let api = Api::new(3600).await;
    let client = api.with_client_id();
    client.accounts().get_me().await.unwrap();
    *api.forgotten.lock().unwrap() = vec!["Bearer t1"];
    client.accounts().get_me().await.unwrap();
    assert_eq!(api.sent(), ["Bearer t1", "Bearer t1", "Bearer t2"]);
    *api.forgotten.lock().unwrap() = vec!["Bearer t2", "Bearer t3"];
    let error = client.accounts().get_me().await.unwrap_err();
    assert!(error.is_not_authenticated());
    assert_eq!(api.pick(true).len(), 3);
}

#[tokio::test]
async fn an_expired_token_is_not_used() {
    let api = Api::new(1).await;
    let client = api.with_client_id();
    client.accounts().get_me().await.unwrap();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    client.accounts().get_me().await.unwrap();
    assert_eq!(api.sent(), ["Bearer t1", "Bearer t2"]);
}

#[tokio::test]
async fn many_calls_at_once_ask_for_one_token() {
    let api = Api::new(3600).await;
    let client = api.with_client_id();
    let calls: Vec<_> = (0..5)
        .map(|_| {
            // A copy goes to another thread, and shares the token.
            let client = client.clone();
            tokio::spawn(async move { client.accounts().get_me().await })
        })
        .collect();
    for call in calls {
        call.await.unwrap().unwrap();
    }
    assert_eq!(api.pick(true).len(), 1);
    assert_eq!(api.sent(), ["Bearer t1"; 5]);
}

#[tokio::test]
async fn a_secret_is_only_sent_over_https() {
    let builder = Bank::builder().client_id("me").client_secret("s3cret");
    let error = builder
        .token_url("http://bank.test/token")
        .build()
        .unwrap_err();
    assert!(matches!(&error, Error::Invalid(_)));
    let shown = format!("{error} {error:?}");
    assert!(
        shown.contains("https") && !shown.contains("s3cret"),
        "{shown}"
    );
}

#[tokio::test]
async fn several_credentials_go_together() {
    let api = Api::new(3600).await;
    let builder = api.builder().token("jwt").app_key("k").person("ada:pw");
    let client = builder.build().unwrap();
    assert_eq!(client.accounts().list_rates().await.unwrap(), [1.5]);
    assert!(!format!("{client:?}").contains("jwt"));
    let client = api.builder().person("ada:pw").build().unwrap();
    client.accounts().get_me().await.unwrap();
    assert_eq!(api.sent(), ["Bearer jwt", "Basic YWRhOnB3"]);
    assert_eq!(api.pick(false)[0].query(), "key=k");
}

#[tokio::test]
async fn the_word_bearer_is_not_repeated() {
    let api = Api::new(3600).await;
    for token in ["Bearer jwt", "bearer jwt", "jwt"] {
        let client = api.builder().token(token).build().unwrap();
        client.accounts().get_me().await.unwrap();
    }
    assert_eq!(api.sent(), ["Bearer jwt"; 3]);
}

#[tokio::test]
async fn a_token_may_be_a_function() {
    let api = Api::new(3600).await;
    let count = Arc::new(AtomicUsize::new(0));
    let source = move || {
        let count = Arc::clone(&count);
        async move { Ok(format!("f{}", count.fetch_add(1, Ordering::Relaxed))) }
    };
    let builder = api.builder().client_id("me").client_secret("s3cret");
    let client = builder.token_from(source).build().unwrap();
    client.accounts().get_me().await.unwrap();
    client.accounts().get_me().await.unwrap();
    assert_eq!(api.sent(), ["Bearer f0", "Bearer f1"]);
    let builder = api
        .builder()
        .token_from(|| async { Err("the vault is closed".into()) });
    let error = builder
        .build()
        .unwrap()
        .accounts()
        .get_me()
        .await
        .unwrap_err();
    assert!(error.to_string().contains("the vault is closed"));
}

/// Runs one of the tests below in another process, with these variables: those of
/// this one are shared by every test.
fn with_variables(test: &str, variables: &[(&str, &str)]) {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args([test, "--exact", "--ignored"]);
    let output = command.envs(variables.iter().copied()).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && text.contains("1 passed"),
        "{text}"
    );
}

#[test]
fn credentials_come_from_variables() {
    let id = [
        ("BANK_APP_KEY", "k"),
        ("BANK_CLIENT_ID", "me"),
        ("BANK_CLIENT_SECRET", "s"),
    ];
    with_variables("in_other_process_a_client_id", &id);
    with_variables(
        "in_other_process_a_token",
        &[id.as_slice(), &[("BANK_TOKEN", "own")]].concat(),
    );
}

#[tokio::test]
#[ignore = "credentials_come_from_variables runs it"]
async fn in_other_process_a_client_id() {
    let api = Api::new(3600).await;
    api.builder()
        .build()
        .unwrap()
        .accounts()
        .get_me()
        .await
        .unwrap();
    assert_eq!(api.sent(), ["Bearer t1"]);
    assert_eq!(api.pick(false)[0].query(), "key=k");
}

#[tokio::test]
#[ignore = "credentials_come_from_variables runs it"]
async fn in_other_process_a_token() {
    let api = Api::new(3600).await;
    api.builder()
        .build()
        .unwrap()
        .accounts()
        .get_me()
        .await
        .unwrap();
    assert_eq!(api.sent(), ["Bearer own"]);
}
