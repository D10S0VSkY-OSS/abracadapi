//! The login of a person with a browser, for a program that runs on their machine.

use std::{
    fmt,
    pin::Pin,
    sync::Arc,
    time::{Duration, SystemTime},
};

use reqwest::{Client, ClientBuilder, Url, redirect::Policy};
use serde_json::Value;
use tokio::sync::Mutex;

pub use crate::flow::Places;
use crate::{
    flow::{Program, Waiting, open},
    http::{BoxError, Error, Result, from_env},
};

/// How long a token serves when the server does not say it.
const LIFE: f64 = 300.0;
/// The last seconds in which a token is not used: it could expire on the way.
const MARGIN: f64 = 30.0;

type Open = Box<dyn FnOnce(&Url) -> std::result::Result<(), BoxError> + Send>;
type Token = Pin<Box<dyn Future<Output = std::result::Result<String, BoxError>> + Send>>;

/// How a person logs in. It ends with `ask`.
#[must_use]
pub struct BrowserLogin {
    places: Places<'static>,
    base_url: String,
    id: Option<String>,
    secret: Option<String>,
    scopes: String,
    refresh: Option<String>,
    port: u16,
    more: Vec<(String, String)>,
    open: Open,
    client: ClientBuilder,
}

/// The token of a person, which is renewed while the server allows it. Copies share it. Give it
/// to a client with `.token_from(session.source())`.
#[derive(Clone)]
pub struct BrowserSession(Arc<Inner>);

struct Inner {
    client: Client,
    url: Url,
    id: String,
    secret: Option<String>,
    current: Mutex<Current>,
}

struct Current {
    token: String,
    /// By the clock of the wall, because a laptop sleeps.
    end: SystemTime,
    refresh: Option<String>,
}

impl BrowserLogin {
    /// `id` and `secret` are the variables that have them.
    pub(crate) fn new(places: Places<'static>, base_url: &str, id: &str, secret: &str) -> Self {
        Self {
            places,
            base_url: base_url.to_owned(),
            id: from_env(id),
            secret: from_env(secret),
            scopes: String::new(),
            refresh: None,
            port: 0,
            more: Vec::new(),
            open: Box::new(|page| {
                let help = "there is no browser here: show the page with `open_page`";
                open(page).map_err(|_| help.into())
            }),
            client: ClientBuilder::new(),
        }
    }

    /// What the API gave to your application.
    pub fn client_id(mut self, value: impl Into<String>) -> Self {
        self.id = Some(value.into());
        self
    }

    /// Only when the API asks for it. A program that others install cannot keep one.
    pub fn client_secret(mut self, value: impl Into<String>) -> Self {
        self.secret = Some(value.into());
        self
    }

    /// What the token is for, with spaces in between.
    pub fn scopes(mut self, value: impl Into<String>) -> Self {
        self.scopes = value.into();
        self
    }

    /// That of an earlier session. While it serves, there is no need for the browser.
    pub fn refresh_token(mut self, value: impl Into<String>) -> Self {
        self.refresh = Some(value.into());
        self
    }

    /// The port of this machine that gets the answer, when the API only accepts one address:
    /// `http://127.0.0.1:PORT/callback`. Any that is free by default.
    pub fn port(mut self, value: u16) -> Self {
        self.port = value;
        self
    }

    /// One more value for the page, such as `audience`.
    pub fn param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.more.push((name.into(), value.into()));
        self
    }

    /// What to do with the address of the page, instead of opening it.
    pub fn open_page(mut self, show: impl FnOnce(&Url) + Send + 'static) -> Self {
        self.open = Box::new(|page| {
            show(page);
            Ok(())
        });
        self
    }

    /// Another address for the API.
    pub fn base_url(mut self, value: impl Into<String>) -> Self {
        self.base_url = value.into();
        self
    }

    /// The HTTP client to start from, with its own certificates or proxy.
    pub fn http_client(mut self, value: ClientBuilder) -> Self {
        self.client = value;
        self
    }

    /// Opens the page and waits until the person says yes, five minutes at most.
    pub async fn ask(self) -> Result<BrowserSession> {
        let Some(id) = self.id.filter(|id| !id.is_empty()) else {
            return Err(Error::Invalid("the login needs a `client_id`".to_owned()));
        };
        let base = Url::parse(&self.base_url)
            .map_err(|_| Error::Invalid("the base URL is not a full address".to_owned()))?;
        // A code or a secret never follows a redirect to another host.
        let client = self.client.redirect(Policy::none());
        let client = client.timeout(Duration::from_secs(60)).build()?;
        let (page, url) = self.places.find(&client, &base).await.map_err(failed)?;
        let session = BrowserSession(Arc::new(Inner {
            client,
            url,
            id,
            secret: self.secret,
            current: Mutex::new(Current {
                token: String::new(),
                end: SystemTime::UNIX_EPOCH,
                refresh: self.refresh,
            }),
        }));
        // An old one that does not serve is not an error: the person logs in again.
        if session.token().await.is_ok() {
            return Ok(session);
        }
        let waiting = Waiting::start(self.port).await.map_err(failed)?;
        let is_open_id = self.scopes.is_empty() && !self.places.discovery.is_empty();
        let scopes = if is_open_id { "openid" } else { &self.scopes };
        let page = waiting.page(page, &session.0.id, scopes, &self.more);
        (self.open)(&page).map_err(Error::Token)?;
        let Inner { client, url, .. } = &*session.0;
        let answer = waiting.finish(client, url, session.program()).await;
        let mut current = session.0.current.lock().await;
        current.refresh = None;
        current.save(&answer.map_err(failed)?);
        drop(current);
        Ok(session)
    }
}

impl BrowserSession {
    /// The token, or a new one when it has ended.
    pub async fn token(&self) -> Result<String> {
        let mut current = self.0.current.lock().await;
        if SystemTime::now() < current.end {
            return Ok(current.token.clone());
        }
        let ended = || failed("the login has ended: log in again".to_owned());
        let refresh = current.refresh.clone().ok_or_else(ended)?;
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh.as_str()),
        ];
        let Inner { client, url, .. } = &*self.0;
        let answer = self.program().exchange(client, url, &form).await;
        current.save(&answer.map_err(|why| failed(format!("log in again: {why}")))?);
        Ok(current.token.clone())
    }

    /// To log in again without the browser. Keep it where only the person can read it. It may
    /// change with each new token.
    pub async fn refresh_token(&self) -> Option<String> {
        self.0.current.lock().await.refresh.clone()
    }

    /// The function that a client asks for a token.
    pub fn source(&self) -> impl Fn() -> Token + Send + Sync + 'static {
        let session = self.clone();
        move || {
            let session = session.clone();
            Box::pin(async move { session.token().await.map_err(BoxError::from) })
        }
    }

    fn program(&self) -> Program<'_> {
        Program {
            id: &self.0.id,
            secret: self.0.secret.as_deref(),
        }
    }
}

impl Current {
    /// Keeps the answer of the server of tokens. Some give the next refresh token only when it
    /// changes.
    fn save(&mut self, answer: &Value) {
        let text = |key: &str| answer.get(key).and_then(Value::as_str).map(str::to_owned);
        self.token = text("access_token").unwrap_or_default();
        self.refresh = text("refresh_token").or(self.refresh.take());
        let life = answer.get("expires_in").and_then(seconds).unwrap_or(LIFE);
        let life = (life - MARGIN).clamp(1.0, 1e9);
        self.end = SystemTime::now() + Duration::from_secs_f64(life);
    }
}

impl fmt::Debug for BrowserSession {
    /// Without the token.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrowserSession").finish_non_exhaustive()
    }
}

/// Some servers write the number as a text.
fn seconds(value: &Value) -> Option<f64> {
    let life = value.as_f64().or_else(|| value.as_str()?.parse().ok());
    life.filter(|life| life.is_finite())
}

fn failed(reason: String) -> Error {
    Error::Token(reason.into())
}
