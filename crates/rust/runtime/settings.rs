use std::{
    env,
    pin::Pin,
    sync::Arc,
    time::{Duration, SystemTime},
};

use reqwest::{ClientBuilder, Request};

use super::BoxError;

pub(super) type TokenSource =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Result<String, BoxError>> + Send>> + Send + Sync>;

/// Signs a request for a service of AWS.
pub type Signer = for<'a> fn(
    &'a mut Request,
    &'a str,
    Option<&'a str>,
    SystemTime,
) -> Pin<Box<dyn Future<Output = Signed> + Send + 'a>>;

/// Whether a request could be signed, or why not.
pub type Signed = std::result::Result<(), &'static str>;

/// Where a credential goes, with the name that it has there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// `Authorization: Bearer ...`
    Bearer,
    /// `Authorization: Basic ...`, from `user:password`.
    Basic,
    Header(&'static str),
    Query(&'static str),
    Cookie(&'static str),
    /// The signature that a service of AWS asks for, from `KEY_ID:SECRET`.
    Aws(&'static str),
}

/// One of the credentials that the API takes.
pub(super) struct Credential {
    pub name: &'static str,
    pub place: Place,
    pub secret: Option<String>,
}

/// How a client is made.
pub struct Settings {
    pub base_url: String,
    pub timeout: Duration,
    pub max_retries: u32,
    pub headers: Vec<(String, String)>,
    pub client: ClientBuilder,
    pub idempotency_header: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub scopes: String,
    /// Where an identifier and a secret are changed for a token.
    pub token_url: String,
    pub signer: Option<Signer>,
    pub(super) credentials: Vec<Credential>,
    pub(super) token_from: Option<TokenSource>,
}

impl Settings {
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.to_owned(),
            timeout: Duration::from_secs(60),
            max_retries: 2,
            headers: Vec::new(),
            client: ClientBuilder::new(),
            idempotency_header: None,
            client_id: None,
            client_secret: None,
            scopes: String::new(),
            token_url: String::new(),
            signer: None,
            credentials: Vec::new(),
            token_from: None,
        }
    }

    /// One more credential that the API takes. `variable` has it when the person does
    /// not give it.
    pub fn add(&mut self, name: &'static str, place: Place, variable: &str) {
        self.credentials.push(Credential {
            name,
            place,
            secret: from_env(variable),
        });
    }

    /// Gives a credential by its name.
    pub fn give(&mut self, name: &str, secret: impl Into<String>) {
        let mut all = self.credentials.iter_mut();
        if let Some(one) = all.find(|one| one.name == name) {
            one.secret = Some(secret.into()).filter(|secret| !secret.is_empty());
        }
    }

    /// Asks for the first credential before each call.
    pub fn give_from<F, T>(&mut self, source: F)
    where
        F: Fn() -> T + Send + Sync + 'static,
        T: Future<Output = Result<String, BoxError>> + Send + 'static,
    {
        self.token_from = Some(Arc::new(move || Box::pin(source())));
    }

    /// Whether there is a token, so that there is no need to ask for one.
    pub(super) fn has_token(&self) -> bool {
        let first = self.credentials.first();
        self.token_from.is_some() || first.is_some_and(|one| one.secret.is_some())
    }
}

/// The variable of the environment, when it has something.
pub fn from_env(variable: &str) -> Option<String> {
    env::var(variable).ok().filter(|text| !text.is_empty())
}
