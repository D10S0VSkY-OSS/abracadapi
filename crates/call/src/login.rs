//! Gets the token of a person with a browser: the authorization code flow with PKCE, and an
//! answer that comes to this machine.

use std::time::Duration;

use abracadapi_spec::Login;
use anyhow::{Context, Result, bail};
use aws_lc_rs::{digest, rand};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use reqwest::{Client, Url, redirect::Policy};
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};

use crate::{http::is_local, oauth::exchange, session::Session};

/// What a person takes at most to say yes.
const PATIENCE: Duration = Duration::from_secs(300);
const LONGEST_LINE: u64 = 16 * 1024;

/// A program that asks for the token of a person.
pub struct Asking {
    /// What starts the variables. It is also the name of the login.
    pub name: String,
    pub base_url: String,
    pub client_id: String,
    /// Programs that a person installs have none.
    pub client_secret: Option<String>,
    /// Separated by spaces.
    pub scopes: String,
    /// More values for the page, as in `audience=shop`.
    pub more: Vec<(String, String)>,
    /// Zero takes any that is free.
    pub port: u16,
}

/// Waits until the person says yes. `show` gets the address of the page.
pub fn login(how: &Login, asking: &Asking, show: impl FnOnce(&Url)) -> Result<Session> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(ask(how, asking, show))
}

async fn ask(how: &Login, asking: &Asking, show: impl FnOnce(&Url)) -> Result<Session> {
    let base = Url::parse(&asking.base_url).context("the address of the API is not a full URL")?;
    let client = Client::builder()
        .user_agent(concat!("abracadapi/", env!("CARGO_PKG_VERSION")))
        // A code or a secret never follows a redirect to another host.
        .redirect(Policy::none())
        .timeout(Duration::from_secs(60))
        .build()?;
    let (mut page, token_url) = pages(how, &base, &client).await?;
    let mut session = Session::new(&asking.name, &base, &token_url, &asking.client_id)?;
    let listener = TcpListener::bind(("127.0.0.1", asking.port)).await;
    let listener = listener.with_context(|| format!("cannot use the port {}", asking.port))?;
    let redirect = format!("http://127.0.0.1:{}/callback", listener.local_addr()?.port());
    let (state, verifier) = (random()?, random()?);
    let challenge = digest::digest(&digest::SHA256, verifier.as_bytes());
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(challenge);
    let is_discovered = matches!(how, Login::Discover(_));
    let scopes = if asking.scopes.is_empty() && is_discovered { "openid" } else { &asking.scopes };
    page.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &asking.client_id)
        .append_pair("redirect_uri", &redirect)
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .extend_pairs((!scopes.is_empty()).then_some(("scope", scopes)))
        .extend_pairs(&asking.more);
    show(&page);
    let code = tokio::time::timeout(PATIENCE, code(&listener, &state)).await;
    let code = code.context("nobody finished the login in five minutes")??;
    let form = [
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &redirect),
        ("code_verifier", &verifier),
    ];
    let secret = asking.client_secret.as_deref();
    session.save(&exchange(&client, &token_url, &asking.client_id, secret, &form).await?)?;
    Ok(session)
}

/// The page for the person and the server of tokens. A code or a secret never travels in the clear.
async fn pages(how: &Login, base: &Url, client: &Client) -> Result<(Url, Url)> {
    let full = |text: &str| {
        let url = base.join(text).with_context(|| format!("{text} is not an address"))?;
        if url.scheme() != "https" && !(url.scheme() == "http" && is_local(&url)) {
            bail!("{url}: a login is only done over https");
        }
        Ok(url)
    };
    let url = match how {
        Login::Pages { authorization_url, token_url, .. } => {
            return Ok((full(authorization_url)?, full(token_url)?));
        }
        Login::Discover(url) => full(url)?,
    };
    let answer = client.get(url.clone()).send().await?.error_for_status()?;
    let all: Value = answer.json().await.with_context(|| format!("{url} is not JSON"))?;
    let read = |key: &str| {
        let text = all.get(key).and_then(Value::as_str);
        full(text.with_context(|| format!("{url} has no {key}"))?)
    };
    Ok((read("authorization_endpoint")?, read("token_endpoint")?))
}

fn random() -> Result<String> {
    let mut bytes = [0; 32];
    rand::fill(&mut bytes).ok().context("the system has no random numbers")?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

/// The code that the browser brings. Other pages may call this port too, and they do not know
/// the state.
async fn code(listener: &TcpListener, state: &str) -> Result<String> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        let line = tokio::time::timeout(Duration::from_secs(5), first_line(&mut stream)).await;
        let Ok(Ok(line)) = line else { continue };
        let path = line.split(' ').nth(1).unwrap_or_default();
        let Ok(url) = Url::parse(&format!("http://127.0.0.1{path}")) else { continue };
        let given = |key: &str| {
            let mut all = url.query_pairs();
            all.find(|(name, _)| name == key).map(|(_, value)| value.into_owned())
        };
        if url.path() != "/callback" || given("state").as_deref() != Some(state) {
            let _ = reply(&mut stream, "404 Not Found", "This page is only for a login.").await;
            continue;
        }
        if let Some(code) = given("code") {
            let _ = reply(&mut stream, "200 OK", "Done. You can close this page.").await;
            return Ok(code);
        }
        let _ = reply(&mut stream, "200 OK", "The login did not finish.").await;
        let reason = given("error_description").or(given("error")).unwrap_or_default();
        bail!("the login was refused: {}", reason.replace(char::is_control, " "));
    }
}

async fn first_line(stream: &mut TcpStream) -> std::io::Result<String> {
    let mut line = String::new();
    BufReader::new(stream.take(LONGEST_LINE)).read_line(&mut line).await?;
    Ok(line)
}

async fn reply(stream: &mut TcpStream, status: &str, text: &str) -> std::io::Result<()> {
    let head = "content-type: text/plain\r\nconnection: close";
    let answer =
        format!("HTTP/1.1 {status}\r\n{head}\r\ncontent-length: {}\r\n\r\n{text}", text.len());
    stream.write_all(answer.as_bytes()).await?;
    stream.shutdown().await
}
