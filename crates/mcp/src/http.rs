use std::time::Duration;

use anyhow::{Context, Result, bail};
use api2sdk_spec::Auth;
use reqwest::{
    Client, RequestBuilder, Response, Url,
    header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, COOKIE, HeaderValue},
    multipart::Form,
    redirect::{Attempt, Policy},
};

use crate::request::{Payload, Request};

const MAX_REDIRECTS: usize = 5;
/// More text than this fills the memory of the agent with one answer.
const MAX_TEXT: usize = 100_000;

/// Where the calls go and with which credential.
pub struct Target {
    base: Url,
    auth: Auth,
    secret: Option<String>,
    client: Client,
}

/// What the API answered, ready for the agent.
pub struct Answer {
    pub ok: bool,
    pub text: String,
}

impl Target {
    pub fn new(base: &str, auth: Auth, secret: Option<String>, timeout: Duration) -> Result<Self> {
        let base = Url::parse(base).with_context(|| format!("{base} is not a full URL"))?;
        if !matches!(base.scheme(), "http" | "https") {
            bail!("{base}: only http and https are supported");
        }
        let client = Client::builder()
            .user_agent(concat!("api2sdk/", env!("CARGO_PKG_VERSION")))
            .redirect(Policy::custom(same_origin))
            .timeout(timeout)
            .build()?;
        Ok(Self { base, auth, secret, client })
    }

    /// Whether the credential would travel in the clear to another machine.
    pub fn is_exposed(&self) -> bool {
        let local = matches!(self.base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        self.secret.is_some() && self.base.scheme() == "http" && !local
    }

    pub async fn send(&self, request: Request) -> Result<Answer> {
        let url = format!("{}{}", self.base.as_str().trim_end_matches('/'), request.path);
        let url = Url::parse(&url).context("the address of the call is not valid")?;
        let method = request.method.parse().context("unknown method")?;
        let mut builder = self.client.request(method, url).header(ACCEPT, "application/json, */*");
        for (name, value) in request.headers {
            builder = builder.header(name, value);
        }
        builder = match request.payload {
            Payload::None => builder,
            Payload::Bytes { content_type, bytes } => {
                builder.header(CONTENT_TYPE, content_type).body(bytes)
            }
            Payload::Parts(parts) => {
                let add = |form: Form, (name, value)| form.text::<String, String>(name, value);
                builder.multipart(parts.into_iter().fold(Form::new(), add))
            }
        };
        // The address may carry the credential, so it never reaches an error text.
        let response = self.sign(builder)?.send().await.map_err(reqwest::Error::without_url)?;
        read(response).await
    }

    fn sign(&self, builder: RequestBuilder) -> Result<RequestBuilder> {
        let Some(secret) = &self.secret else { return Ok(builder) };
        let hidden = |text: String| -> Result<HeaderValue> {
            // The original error would show the credential.
            let Ok(mut value) = HeaderValue::from_str(&text) else {
                bail!("the credential has characters that a header cannot carry")
            };
            value.set_sensitive(true);
            Ok(value)
        };
        Ok(match &self.auth {
            Auth::Bearer => builder.header(AUTHORIZATION, hidden(format!("Bearer {secret}"))?),
            Auth::Basic => {
                let (user, password) = secret.split_once(':').unwrap_or((secret, ""));
                builder.basic_auth(user, Some(password))
            }
            Auth::Header(name) => builder.header(name, hidden(secret.clone())?),
            Auth::Cookie(name) => builder.header(COOKIE, hidden(format!("{name}={secret}"))?),
            Auth::Query(name) => {
                let (client, request) = builder.build_split();
                let mut request = request.map_err(reqwest::Error::without_url)?;
                request.url_mut().query_pairs_mut().append_pair(name, secret);
                RequestBuilder::from_parts(client, request)
            }
        })
    }
}

/// Follows a redirect only inside the same origin, so that no credential, in
/// whatever header it travels, reaches another host.
fn same_origin(attempt: Attempt) -> reqwest::redirect::Action {
    let previous = attempt.previous().last();
    let same = previous.is_some_and(|url| url.origin() == attempt.url().origin());
    if same && attempt.previous().len() <= MAX_REDIRECTS {
        attempt.follow()
    } else {
        attempt.stop()
    }
}

async fn read(response: Response) -> Result<Answer> {
    let status = response.status();
    let kind = response.headers().get(CONTENT_TYPE).and_then(|value| value.to_str().ok());
    let kind = kind.unwrap_or_default().to_owned();
    let readable = kind.is_empty()
        || ["json", "text/", "xml", "yaml", "javascript"].iter().any(|part| kind.contains(part));
    let mut text = if readable {
        response.text().await.map_err(reqwest::Error::without_url)?
    } else {
        let size = response.bytes().await.map_err(reqwest::Error::without_url)?.len();
        format!("({size} bytes of {kind})")
    };
    if text.len() > MAX_TEXT {
        let total = text.len();
        text.truncate(text.floor_char_boundary(MAX_TEXT));
        text.push_str(&format!("\n… cut: {total} bytes in total. Ask for fewer results."));
    }
    let ok = status.is_success();
    if !ok || text.is_empty() {
        text = format!("HTTP {status}\n{text}").trim_end().to_owned();
    }
    Ok(Answer { ok, text })
}
