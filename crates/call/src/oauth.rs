//! Tokens that end and are asked for again: with an identifier and a secret (the client
//! credentials flow), or with what the login of a person left.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use reqwest::{Client, Url};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::{
    http::is_local,
    session::{Session, now},
};

/// How long a token serves when the server does not say it.
const DEFAULT_LIFE: u64 = 300;
/// A token is not used in its last seconds: it could expire on the way.
const MARGIN: u64 = 30;

pub struct Grant {
    /// Where to ask. It may be relative to the address of the API.
    pub token_url: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    /// Separated by spaces. Empty asks for the ones that the server gives by default.
    pub scopes: String,
    /// The login of a person, which takes the place of the flow without one.
    pub session: Option<Session>,
}

pub(crate) struct Tokens {
    url: Url,
    grant: Grant,
    current: Mutex<Current>,
}

#[derive(Default)]
struct Current {
    token: Option<(String, Instant)>,
    session: Option<Session>,
}

impl Tokens {
    pub fn new(mut grant: Grant, base: &Url) -> Result<Self> {
        let url = base.join(&grant.token_url).context("the address of the token is not valid")?;
        if url.scheme() != "https" && !is_local(&url) {
            bail!("{url}: a secret is only sent over https");
        }
        let session = grant.session.take();
        if let Some(session) = &session
            && session.origin != base.origin().ascii_serialization()
        {
            bail!("the login is for {}, and not for {base}: log in again", session.origin);
        }
        let token = session.as_ref().and_then(fresh);
        Ok(Self { url, grant, current: Mutex::new(Current { token, session }) })
    }

    /// The token, and whether it was asked for right now.
    pub async fn get(&self, client: &Client) -> Result<(String, bool)> {
        let mut current = self.current.lock().await;
        if let Some((token, _)) = current.token.as_ref().filter(|(_, end)| *end > Instant::now()) {
            return Ok((token.clone(), false));
        }
        let (token, end) = match &mut current.session {
            Some(session) => self.refresh(client, session).await?,
            None => self.ask(client).await?,
        };
        current.token = Some((token.clone(), end));
        Ok((token, true))
    }

    pub async fn forget(&self, token: &str) {
        let mut current = self.current.lock().await;
        current.token.take_if(|(old, _)| old == token);
        if let Some(session) = current.session.as_mut().filter(|session| session.token == token) {
            session.end = 0;
        }
    }

    async fn ask(&self, client: &Client) -> Result<(String, Instant)> {
        let Grant { client_id, client_secret, scopes, .. } = &self.grant;
        let mut form = vec![("grant_type", "client_credentials")];
        if !scopes.is_empty() {
            form.push(("scope", scopes));
        }
        let secret = client_secret.as_deref();
        let answer = exchange(client, &self.url, client_id, secret, &form).await?;
        let token = answer.get("access_token").and_then(Value::as_str).unwrap_or_default();
        let life = answer.get("expires_in").and_then(Value::as_u64).unwrap_or(DEFAULT_LIFE);
        Ok((token.to_owned(), end(life)))
    }

    async fn refresh(&self, client: &Client, session: &mut Session) -> Result<(String, Instant)> {
        // Another program with the same login may have a new one already, and a server may take
        // each refresh token only once.
        let old = session.token.clone();
        session.reload();
        if let Some(new) = fresh(session).filter(|(new, _)| *new != old) {
            return Ok(new);
        }
        let Some(refresh) = session.refresh.clone() else {
            bail!("the login has ended: log in again");
        };
        let form = [("grant_type", "refresh_token"), ("refresh_token", &refresh)];
        let secret = self.grant.client_secret.as_deref();
        let answer = exchange(client, &self.url, &session.client_id, secret, &form).await;
        session.save(&answer.context("the login has ended: log in again")?)?;
        Ok((session.token.clone(), end(session.end.saturating_sub(now()))))
    }
}

fn end(life: u64) -> Instant {
    Instant::now() + Duration::from_secs(life.saturating_sub(MARGIN).clamp(1, 365 * 86_400))
}

/// The token of a session that has not ended.
fn fresh(session: &Session) -> Option<(String, Instant)> {
    let left = session.end.checked_sub(now()).filter(|left| *left > MARGIN)?;
    Some((session.token.clone(), end(left)))
}

/// Asks the server of tokens. The standard asks servers to take the secret in the header. Some
/// only take it in the body, so that is the second try.
pub(crate) async fn exchange(
    client: &Client,
    url: &Url,
    id: &str,
    secret: Option<&str>,
    form: &[(&str, &str)],
) -> Result<Value> {
    let send = async |in_body: bool| {
        let mut form = form.to_vec();
        let mut request = client.post(url.clone()).header("accept", "application/json");
        match secret {
            Some(secret) if !in_body => request = request.basic_auth(id, Some(secret)),
            _ => form.push(("client_id", id)),
        }
        form.extend(secret.filter(|_| in_body).map(|secret| ("client_secret", secret)));
        request.form(&form).send().await.map_err(reqwest::Error::without_url)
    };
    let mut response = send(false).await?;
    if secret.is_some() && response.status().is_client_error() {
        response = send(true).await?;
    }
    let status = response.status();
    let answer: Value = response.json().await.unwrap_or_default();
    if answer.get("access_token").and_then(Value::as_str).is_none() {
        let reason = answer.get("error").and_then(Value::as_str).unwrap_or("no token");
        bail!("{url} did not give a token: HTTP {status}, {reason}");
    }
    Ok(answer)
}
