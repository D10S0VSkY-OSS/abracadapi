//! Changes an identifier and a secret for a token (OAuth client credentials).

use std::time::{Duration, Instant};

use reqwest::{Client, Url, header::CONTENT_TYPE};
use serde_json::Value;
use tokio::sync::Mutex;

use super::{Answer, Error, Result, Settings, values};

/// How long a token serves when the server does not say it.
const LIFE: f64 = 300.0;
/// The last seconds in which a token is not used: it could expire on the way.
const MARGIN: f64 = 30.0;

pub(super) struct Tokens {
    url: Url,
    id: String,
    secret: String,
    scopes: String,
    /// The token and when it ends. The lock is held while asking for one, so that
    /// calls at the same time make only one request.
    current: Mutex<Option<(String, Instant)>>,
}

impl Tokens {
    /// `None` when there is nothing to change, or a token already.
    pub fn new(settings: &Settings, base: &Url) -> Result<Option<Self>> {
        let (Some(id), Some(secret), false) = (
            &settings.client_id,
            &settings.client_secret,
            settings.has_token(),
        ) else {
            return Ok(None);
        };
        // It may be relative to the address of the API.
        let url = base.join(&settings.token_url);
        let url = url.map_err(|_| Error::Invalid("the token URL is not valid".to_owned()))?;
        let is_local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if url.scheme() != "https" && !is_local {
            let reason = "the token URL is not https, and a secret is only sent over https";
            return Err(Error::Invalid(reason.to_owned()));
        }
        Ok(Some(Self {
            url,
            id: id.clone(),
            secret: secret.clone(),
            scopes: settings.scopes.clone(),
            current: Mutex::new(None),
        }))
    }

    pub async fn get(&self, client: &Client) -> Result<String> {
        let mut current = self.current.lock().await;
        if let Some((token, end)) = &*current
            && Instant::now() < *end
        {
            return Ok(token.clone());
        }
        // The standard asks servers to take the secret in the header; some only take
        // it in the body.
        let mut answer = self.ask(client, false).await?;
        if answer.status.is_client_error() {
            answer = self.ask(client, true).await?;
        }
        let (token, life) = read(&answer.good()?.body)?;
        *current = Instant::now()
            .checked_add(life)
            .map(|end| (token.clone(), end));
        Ok(token)
    }

    /// Another call may have asked for a new one already, and that one stays.
    pub async fn forget(&self, old: &str) {
        let mut current = self.current.lock().await;
        current.take_if(|(token, _)| token == old);
    }

    async fn ask(&self, client: &Client, in_body: bool) -> Result<Answer> {
        let mut form = vec![("grant_type", "client_credentials")];
        if !self.scopes.is_empty() {
            form.push(("scope", self.scopes.as_str()));
        }
        let mut request = client.post(self.url.clone());
        if in_body {
            form.push(("client_id", &self.id));
            form.push(("client_secret", &self.secret));
        } else {
            request = request.basic_auth(&self.id, Some(&self.secret));
        }
        let request = request
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(values::form(form));
        Ok(Answer::read(request.send().await?, false).await?)
    }
}

/// The token of an answer and how long it serves.
fn read(body: &[u8]) -> Result<(String, Duration)> {
    let answer: Value = serde_json::from_slice(body).unwrap_or_default();
    let Some(token) = answer.get("access_token").and_then(Value::as_str) else {
        // Without the body, because it could have a credential.
        return Err(Error::Reply {
            reason: "the server of tokens did not give one".to_owned(),
            body: String::new(),
        });
    };
    let life = answer.get("expires_in").map(values::plain);
    let life = life.and_then(|life| life.parse().ok());
    let life = life.filter(|life| *life > 0.0).unwrap_or(LIFE);
    let life = Duration::try_from_secs_f64((life - MARGIN).max(1.0));
    Ok((token.to_owned(), life.unwrap_or(Duration::from_secs(1))))
}
