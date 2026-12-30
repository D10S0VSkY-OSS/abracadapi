// The login of a person with a browser: the authorization code flow with PKCE, and an answer
// that comes to this machine.

use std::{
    env, io,
    process::{Command, Stdio},
    time::Duration,
};

use aws_lc_rs::{digest, rand};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use reqwest::{
    Client, Response, Url,
    header::{ACCEPT, CONTENT_TYPE},
};
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};

/// What a person takes at most to say yes.
const PATIENCE: Duration = Duration::from_secs(300);
const LONGEST_LINE: u64 = 16 * 1024;

/// Where the document says that a person logs in. `discovery` gives the other two when it is not
/// empty.
#[derive(Clone, Copy, Debug)]
pub struct Places<'a> {
    pub authorization: &'a str,
    pub token: &'a str,
    pub discovery: &'a str,
}

impl Places<'_> {
    /// The page for the person and the server of tokens. They may be relative to the address of
    /// the API.
    pub async fn find(&self, client: &Client, base: &Url) -> Result<(Url, Url), String> {
        if self.discovery.is_empty() {
            return Ok((full(base, self.authorization)?, full(base, self.token)?));
        }
        let url = full(base, self.discovery)?;
        let sent = client.get(url.clone()).header(ACCEPT, "application/json");
        let (_, all) = read(sent.send().await).await?;
        let find = |key: &str| {
            let text = all.get(key).and_then(Value::as_str);
            full(base, text.ok_or_else(|| format!("{url} has no {key}"))?)
        };
        Ok((find("authorization_endpoint")?, find("token_endpoint")?))
    }
}

/// A code or a secret never travels in the clear.
fn full(base: &Url, text: &str) -> Result<Url, String> {
    let url = base.join(text);
    let url = url.map_err(|_| format!("{text} is not an address"))?;
    let is_local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if url.scheme() != "https" && !(url.scheme() == "http" && is_local) {
        return Err(format!("{url}: a login is only done over https"));
    }
    Ok(url)
}

/// The status and the JSON of an answer, or nothing when it is not JSON.
async fn read(sent: reqwest::Result<Response>) -> Result<(u16, Value), String> {
    let failed = |error: reqwest::Error| error.without_url().to_string();
    let response = sent.map_err(failed)?;
    let status = response.status().as_u16();
    let body = response.bytes().await.map_err(failed)?;
    Ok((status, serde_json::from_slice(&body).unwrap_or_default()))
}

/// Who asks for the token.
#[derive(Clone, Copy)]
pub struct Program<'a> {
    pub id: &'a str,
    /// Programs that a person installs have none.
    pub secret: Option<&'a str>,
}

impl Program<'_> {
    /// Asks the server of tokens. The standard asks servers to take the secret in the header.
    /// Some only take it in the body, so that is the second try.
    pub async fn exchange(
        &self,
        client: &Client,
        url: &Url,
        form: &[(&str, &str)],
    ) -> Result<Value, String> {
        let (mut status, mut answer) = self.send(client, url, form, false).await?;
        if self.secret.is_some() && (400..500).contains(&status) {
            (status, answer) = self.send(client, url, form, true).await?;
        }
        if answer.get("access_token").and_then(Value::as_str).is_none() {
            let reason = answer.get("error").and_then(Value::as_str);
            let reason = reason.unwrap_or("no token").replace(char::is_control, " ");
            return Err(format!(
                "{url} did not give a token: HTTP {status}, {reason}"
            ));
        }
        Ok(answer)
    }

    async fn send(
        &self,
        client: &Client,
        url: &Url,
        form: &[(&str, &str)],
        in_body: bool,
    ) -> Result<(u16, Value), String> {
        let mut request = client.post(url.clone()).header(ACCEPT, "application/json");
        let mut pairs = form.to_vec();
        match self.secret {
            Some(secret) if !in_body => request = request.basic_auth(self.id, Some(secret)),
            secret => {
                pairs.push(("client_id", self.id));
                pairs.extend(secret.map(|secret| ("client_secret", secret)));
            }
        }
        // The query of an address is written as a form.
        let body = Url::parse_with_params("http://form", &pairs);
        let body = body.map_err(|error| error.to_string())?;
        let request = request.header(CONTENT_TYPE, "application/x-www-form-urlencoded");
        let body = body.query().unwrap_or_default().to_owned();
        read(request.body(body).send().await).await
    }
}

/// Waits on this machine for the answer that the browser brings.
pub struct Waiting {
    listener: TcpListener,
    redirect: String,
    state: String,
    verifier: String,
}

impl Waiting {
    /// Zero takes any port that is free.
    pub async fn start(port: u16) -> Result<Self, String> {
        let failed = |_| format!("cannot use the port {port}");
        let listener = TcpListener::bind(("127.0.0.1", port)).await;
        let listener = listener.map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        let redirect = format!("http://127.0.0.1:{port}/callback");
        Ok(Self {
            listener,
            redirect,
            state: random()?,
            verifier: random()?,
        })
    }

    /// The page where the person says yes, with these values and those of `more`.
    pub fn page(&self, mut page: Url, id: &str, scopes: &str, more: &[(String, String)]) -> Url {
        let challenge = digest::digest(&digest::SHA256, self.verifier.as_bytes());
        page.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", id)
            .append_pair("redirect_uri", &self.redirect)
            .append_pair("state", &self.state)
            .append_pair("code_challenge", &BASE64_URL_SAFE_NO_PAD.encode(challenge))
            .append_pair("code_challenge_method", "S256")
            .extend_pairs((!scopes.is_empty()).then_some(("scope", scopes)))
            .extend_pairs(more);
        page
    }

    /// Waits until the person says yes, and changes the answer for a token.
    pub async fn finish(
        self,
        client: &Client,
        url: &Url,
        program: Program<'_>,
    ) -> Result<Value, String> {
        let code = tokio::time::timeout(PATIENCE, self.code()).await;
        let code = code.map_err(|_| "nobody finished the login in five minutes")??;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &self.redirect),
            ("code_verifier", &self.verifier),
        ];
        program.exchange(client, url, &form).await
    }

    /// The code that the browser brings. Other pages may call this port too, and they do not
    /// know the state.
    async fn code(&self) -> Result<String, String> {
        loop {
            let Ok((mut stream, _)) = self.listener.accept().await else {
                return Err("the browser cannot reach this machine".to_owned());
            };
            let line = tokio::time::timeout(Duration::from_secs(5), first_line(&mut stream)).await;
            let Ok(Ok(line)) = line else { continue };
            let path = line.split(' ').nth(1).unwrap_or_default();
            let Ok(url) = Url::parse(&format!("http://127.0.0.1{path}")) else {
                continue;
            };
            let given = |key: &str| {
                let mut all = url.query_pairs();
                let found = all.find(|(name, _)| name == key);
                found.map(|(_, value)| value.into_owned())
            };
            if url.path() != "/callback" || given("state").as_ref() != Some(&self.state) {
                let text = "This page is only for a login.";
                let _ = reply(&mut stream, "404 Not Found", text).await;
                continue;
            }
            if let Some(code) = given("code") {
                let _ = reply(&mut stream, "200 OK", "Done. You can close this page.").await;
                return Ok(code);
            }
            let _ = reply(&mut stream, "200 OK", "The login did not finish.").await;
            let reason = given("error_description").or(given("error"));
            let reason = reason.unwrap_or_default().replace(char::is_control, " ");
            return Err(format!("the login was refused: {reason}"));
        }
    }
}

/// Opens a page in the browser of the person.
pub fn open(page: &Url) -> io::Result<()> {
    let mut command = match env::consts::OS {
        "macos" => Command::new("open"),
        "windows" => Command::new("rundll32"),
        _ => Command::new("xdg-open"),
    };
    if cfg!(windows) {
        command.arg("url.dll,FileProtocolHandler");
    }
    let quiet = command.arg(page.as_str()).stdin(Stdio::null());
    quiet.stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    Ok(())
}

fn random() -> Result<String, String> {
    let mut bytes = [0; 32];
    rand::fill(&mut bytes).map_err(|_| "the system has no random numbers")?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

async fn first_line(stream: &mut TcpStream) -> io::Result<String> {
    let mut line = String::new();
    let mut reader = BufReader::new(stream.take(LONGEST_LINE));
    reader.read_line(&mut line).await?;
    Ok(line)
}

async fn reply(stream: &mut TcpStream, status: &str, text: &str) -> io::Result<()> {
    let length = text.len();
    let head = "content-type: text/plain\r\nconnection: close";
    let answer = format!("HTTP/1.1 {status}\r\n{head}\r\ncontent-length: {length}\r\n\r\n{text}");
    stream.write_all(answer.as_bytes()).await?;
    stream.shutdown().await
}
