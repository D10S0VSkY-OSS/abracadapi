use std::{
    env,
    time::{Duration, SystemTime},
};

use abracadapi_plan::{NamedCredential, credentials, variable};
use abracadapi_spec::{Api, Auth, OAuth};
use anyhow::{Context, Error, Result, bail};
use base64::{Engine, prelude::BASE64_STANDARD};
use reqwest::{
    Certificate, Client, RequestBuilder, Response, StatusCode, Url,
    header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, COOKIE, HeaderMap, HeaderName, HeaderValue},
    multipart::{Form, Part as FormPart},
    redirect::{Attempt, Policy},
};

use crate::{
    aws,
    oauth::{Grant, Tokens},
    request::{Part, Payload, Request},
    session::Session,
};

const MAX_REDIRECTS: usize = 5;

/// Where the calls go and with which credentials.
#[derive(Default)]
pub struct Settings {
    pub base_url: String,
    /// The ones that the person gave. When two use the same place, the first wins.
    pub credentials: Vec<(Auth, String)>,
    /// Asks for a token, which takes the place of the first bearer credential.
    pub grant: Option<Grant>,
    pub timeout: Duration,
    pub user_agent: String,
    /// Sent in every call, before those of the operation: `X-Tenant: a`.
    pub headers: Vec<String>,
    /// Certificates in PEM to trust besides those of the system.
    pub certificates: Option<Vec<u8>>,
    /// The time limit is for each piece of the answer, and not for all of it.
    pub is_stream: bool,
}

impl Settings {
    /// Reads the credentials from variables such as `SHOP_TOKEN`.
    pub fn from_env(api: &Api, name: &str) -> Self {
        let read = |option: &str| {
            env::var(variable(name, option)).ok().filter(|secret| !secret.is_empty())
        };
        let one = |one: NamedCredential| {
            let of_aws = || aws::from_env().filter(|_| matches!(one.auth, Auth::Aws(_)));
            Some((one.auth.clone(), read(&one.name).or_else(of_aws)?))
        };
        let credentials: Vec<_> = credentials(api).into_iter().filter_map(one).collect();
        let pair = read("client_id").zip(read("client_secret"));
        let grant = |oauth: &OAuth| {
            let (client_id, client_secret) = pair?;
            let token_url = read("token_url").unwrap_or_else(|| oauth.token_url.clone());
            let scopes = read("scopes").unwrap_or_default();
            Some(Grant {
                token_url,
                client_id,
                client_secret: Some(client_secret),
                scopes,
                session: None,
            })
        };
        let of_login = || {
            let session = Session::read(name)?;
            Some(Grant {
                token_url: session.token_url.clone(),
                client_id: session.client_id.clone(),
                client_secret: read("client_secret"),
                scopes: String::new(),
                session: Some(session),
            })
        };
        // A token that the person already has needs no change.
        let has_token = read("token").is_some();
        let grant = api
            .login
            .as_ref()
            .filter(|_| !has_token)
            .and_then(|_| of_login())
            .or_else(|| api.oauth.as_ref().filter(|_| !has_token).and_then(grant));
        Self {
            base_url: api.base_url.clone().unwrap_or_default(),
            credentials,
            grant,
            timeout: Duration::from_secs(60),
            user_agent: concat!("abracadapi/", env!("CARGO_PKG_VERSION")).to_owned(),
            ..Self::default()
        }
    }
}

pub struct Target {
    base: Url,
    credentials: Vec<(Auth, String)>,
    tokens: Option<Tokens>,
    headers: HeaderMap,
    client: Client,
}

/// What the API answered.
pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub bytes: Vec<u8>,
}

impl Answer {
    pub fn content_type(&self) -> &str {
        let kind = self.headers.get(CONTENT_TYPE).and_then(|value| value.to_str().ok());
        kind.unwrap_or_default()
    }

    /// Whether the body is text that a person can read.
    pub fn is_text(&self) -> bool {
        let kind = self.content_type();
        let words = ["json", "text/", "xml", "yaml", "javascript"];
        kind.is_empty() || words.iter().any(|part| kind.contains(part))
    }
}

impl Target {
    pub fn new(settings: Settings) -> Result<Self> {
        let base = settings.base_url;
        let base = Url::parse(&base).with_context(|| format!("{base} is not a full URL"))?;
        if !matches!(base.scheme(), "http" | "https") {
            bail!("{base}: only http and https are supported");
        }
        let mut client =
            Client::builder().user_agent(settings.user_agent).redirect(Policy::custom(same_origin));
        client = match settings.is_stream {
            true => client.connect_timeout(settings.timeout).read_timeout(settings.timeout),
            false => client.timeout(settings.timeout),
        };
        if let Some(pem) = settings.certificates {
            let all = Certificate::from_pem_bundle(&pem).context("the certificates are not PEM")?;
            client = client.tls_certs_merge(all);
        }
        let tokens = settings.grant.map(|grant| Tokens::new(grant, &base)).transpose()?;
        let headers = settings.headers.iter().map(|line| header(line)).collect::<Result<_>>()?;
        let (credentials, client) = (settings.credentials, client.build()?);
        Ok(Self { base, credentials, tokens, headers, client })
    }

    /// Whether a credential would travel in the clear to another machine.
    pub fn is_exposed(&self) -> bool {
        let has_secret = !self.credentials.is_empty() || self.tokens.is_some();
        has_secret && self.base.scheme() == "http" && !is_local(&self.base)
    }

    pub async fn send(&self, request: &Request) -> Result<Answer> {
        let response = self.open(request).await?;
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = response.bytes().await.map_err(reqwest::Error::without_url)?.to_vec();
        Ok(Answer { status, headers, bytes })
    }

    /// Gives each piece of the answer as it comes.
    pub async fn stream(
        &self,
        request: &Request,
        take: impl Fn(&[u8]) -> Result<()>,
    ) -> Result<StatusCode> {
        let mut response = self.open(request).await?;
        while let Some(chunk) = response.chunk().await.map_err(reqwest::Error::without_url)? {
            take(&chunk)?;
        }
        Ok(response.status())
    }

    async fn open(&self, request: &Request) -> Result<Response> {
        let Some(tokens) = &self.tokens else { return self.once(request, None).await };
        let (token, is_new) = tokens.get(&self.client).await?;
        let response = self.once(request, Some(&token)).await?;
        // The API may forget a token before the time that it said.
        if response.status() != StatusCode::UNAUTHORIZED || is_new {
            return Ok(response);
        }
        tokens.forget(&token).await;
        let (token, _) = tokens.get(&self.client).await?;
        self.once(request, Some(&token)).await
    }

    async fn once(&self, request: &Request, token: Option<&str>) -> Result<Response> {
        let url = format!("{}{}", self.base.as_str().trim_end_matches('/'), request.path);
        let mut url = Url::parse(&url).context("the address of the call is not valid")?;
        let mut headers = self.sign(&mut url, token)?;
        headers.insert(ACCEPT, HeaderValue::from_static("application/json, */*;q=0.5"));
        self.headers.iter().for_each(|(name, value)| {
            headers.insert(name, value.clone());
        });
        for (name, value) in &request.headers {
            // The name of a header comes from the document, and the value from outside.
            let name: HeaderName = name.parse().with_context(|| format!("header {name:?}"))?;
            headers.append(name, value.parse().context("the value of a header")?);
        }
        let method = request.method.parse().context("unknown method")?;
        let builder = self.client.request(method, url).headers(headers);
        // The address may carry the credential, so it never reaches an error text.
        let mut built =
            fill(builder, &request.payload)?.build().map_err(reqwest::Error::without_url)?;
        let mut all = self.credentials.iter();
        let keys = all.find_map(|(auth, secret)| match auth {
            Auth::Aws(service) => Some((service, secret)),
            _ => None,
        });
        if let Some((service, secret)) = keys {
            aws::sign(&mut built, service, Some(secret), SystemTime::now()).map_err(Error::msg)?;
        }
        self.client.execute(built).await.map_err(|error| error.without_url().into())
    }

    fn sign(&self, url: &mut Url, token: Option<&str>) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        if let Some(token) = token {
            headers.insert(AUTHORIZATION, hidden(&format!("Bearer {token}"))?);
        }
        for (auth, secret) in &self.credentials {
            let (name, value) = match auth {
                Auth::Aws(_) => continue,
                Auth::Bearer => (AUTHORIZATION, bearer(secret)),
                Auth::Basic => (AUTHORIZATION, basic(secret)),
                Auth::Header(name) => {
                    (name.parse().context("the name of a header")?, secret.clone())
                }
                Auth::Query(name) => {
                    url.query_pairs_mut().append_pair(name, secret);
                    continue;
                }
                Auth::Cookie(name) => {
                    headers.append(COOKIE, hidden(&format!("{name}={secret}"))?);
                    continue;
                }
            };
            if !headers.contains_key(&name) {
                headers.insert(name, hidden(&value)?);
            }
        }
        Ok(headers)
    }
}

fn header(line: &str) -> Result<(HeaderName, HeaderValue)> {
    let pair = line.split_once(':').and_then(|(name, value)| {
        Some((name.trim().parse().ok()?, HeaderValue::from_str(value.trim()).ok()?))
    });
    // The value may be a secret, so the message does not repeat it.
    pair.context("a header is written as 'Name: value'")
}

pub(crate) fn is_local(url: &Url) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn hidden(text: &str) -> Result<HeaderValue> {
    // The original error would show the credential.
    let Ok(mut value) = HeaderValue::from_str(text) else {
        bail!("the credential has characters that a header cannot carry")
    };
    value.set_sensitive(true);
    Ok(value)
}

fn bearer(secret: &str) -> String {
    // Some documents ask for the word too, so people paste it.
    let word = secret.get(..7).filter(|word| word.eq_ignore_ascii_case("bearer "));
    format!("Bearer {}", word.and_then(|word| secret.get(word.len()..)).unwrap_or(secret))
}

/// `user:password` as the Basic scheme writes it.
fn basic(secret: &str) -> String {
    let pair = if secret.contains(':') { secret.to_owned() } else { format!("{secret}:") };
    format!("Basic {}", BASE64_STANDARD.encode(pair))
}

fn fill(builder: RequestBuilder, payload: &Payload) -> Result<RequestBuilder> {
    Ok(match payload {
        Payload::None => builder,
        Payload::Bytes { content_type, bytes } => {
            builder.header(CONTENT_TYPE, content_type).body(bytes.clone())
        }
        Payload::Parts(parts) => {
            let add = |form: Form, part: &Part| match part {
                Part::Text { name, value } => form.text(name.clone(), value.clone()),
                Part::File { name, file, bytes } => {
                    let part = FormPart::bytes(bytes.clone()).file_name(file.clone());
                    form.part(name.clone(), part)
                }
            };
            builder.multipart(parts.iter().fold(Form::new(), add))
        }
    })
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
