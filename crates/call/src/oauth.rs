//! Changes an identifier and a secret for a token (the client credentials flow).

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use reqwest::{Client, Url};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::http::is_local;

/// How long a token serves when the server does not say it.
const DEFAULT_LIFE: u64 = 300;
/// A token is not used in its last seconds: it could expire on the way.
const MARGIN: u64 = 30;

pub struct Grant {
    /// Where to ask. It may be relative to the address of the API.
    pub token_url: String,
    pub client_id: String,
    pub client_secret: String,
    /// Separated by spaces. Empty asks for the ones that the server gives by default.
    pub scopes: String,
}

pub(crate) struct Tokens {
    url: Url,
    grant: Grant,
    current: Mutex<Option<(String, Instant)>>,
}

impl Tokens {
    pub fn new(grant: Grant, base: &Url) -> Result<Self> {
        let url = base.join(&grant.token_url).context("the address of the token is not valid")?;
        if url.scheme() != "https" && !is_local(&url) {
            bail!("{url}: a secret is only sent over https");
        }
        Ok(Self { url, grant, current: Mutex::new(None) })
    }

    /// The token, and whether it was asked for right now.
    pub async fn get(&self, client: &Client) -> Result<(String, bool)> {
        let mut current = self.current.lock().await;
        if let Some((token, _)) = current.as_ref().filter(|(_, end)| *end > Instant::now()) {
            return Ok((token.clone(), false));
        }
        let (token, life) = self.ask(client).await?;
        let life = Duration::from_secs(life.saturating_sub(MARGIN).max(1));
        *current = Some((token.clone(), Instant::now() + life));
        Ok((token, true))
    }

    pub async fn forget(&self, token: &str) {
        let mut current = self.current.lock().await;
        if current.as_ref().is_some_and(|(old, _)| old == token) {
            *current = None;
        }
    }

    async fn ask(&self, client: &Client) -> Result<(String, u64)> {
        let Grant { client_id, client_secret, scopes, .. } = &self.grant;
        let mut form = vec![("grant_type", "client_credentials")];
        if !scopes.is_empty() {
            form.push(("scope", scopes));
        }
        // The standard asks servers to take the secret in the header. Some only take
        // it in the body, so that is the second try.
        let request = client.post(self.url.clone()).basic_auth(client_id, Some(client_secret));
        let first = request.form(&form).send().await.map_err(reqwest::Error::without_url)?;
        let response = if first.status().is_client_error() {
            form.extend([("client_id", client_id.as_str()), ("client_secret", client_secret)]);
            let request = client.post(self.url.clone()).form(&form);
            request.send().await.map_err(reqwest::Error::without_url)?
        } else {
            first
        };
        let status = response.status();
        let answer: Value = response.json().await.unwrap_or_default();
        let Some(token) = answer.get("access_token").and_then(Value::as_str) else {
            let reason = answer.get("error").and_then(Value::as_str).unwrap_or("no token");
            bail!("{} did not give a token: HTTP {status}, {reason}", self.url);
        };
        let life = answer.get("expires_in").and_then(Value::as_u64).unwrap_or(DEFAULT_LIFE);
        Ok((token.to_owned(), life))
    }
}
