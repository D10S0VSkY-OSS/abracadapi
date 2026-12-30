//! What every operation is made of. It also makes calls that the document does not describe:
//!
//! ```ignore
//! let mut call = Call::new(Method::GET, "/new/thing");
//! call.query("page", &2, Style::Repeat)?;
//! let answer: serde_json::Value = client.http().json(call).await?;
//! ```

mod call;
mod error;
mod events;
mod form;
mod oauth;
mod page;
mod response;
mod retry;
mod settings;
mod sign;
mod values;

use std::{fmt, sync::Arc};

use reqwest::{
    Client, Response, StatusCode, Url,
    header::{ACCEPT, HeaderMap, HeaderValue, USER_AGENT},
    redirect::{Action, Attempt, Policy},
};
use serde::de::DeserializeOwned;

pub use call::{Body, Call};
pub use error::{ApiError, BoxError, Error, Result};
pub use events::Events;
pub use form::{File, Form};
pub use page::Page;
pub use reqwest::Method;
pub use response::{Head, with_response};
pub use settings::{Place, Settings, Signed, Signer, from_env};
pub use values::{Style, agrees, segment};

use oauth::Tokens;
use settings::{Credential, TokenSource};

const MAX_REDIRECTS: usize = 5;
const AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

/// The connection to the API. Copies share the same one.
#[derive(Clone)]
pub struct Http(Arc<Inner>);

struct Inner {
    client: Client,
    base: Url,
    headers: HeaderMap,
    credentials: Vec<Credential>,
    token_from: Option<TokenSource>,
    signer: Option<Signer>,
    tokens: Option<Tokens>,
    max_retries: u32,
    idempotency_header: Option<String>,
}

/// What the API answered.
#[derive(Debug)]
pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub url: Url,
    pub body: Vec<u8>,
    /// The rest of the answer, when it is read as it comes.
    rest: Option<Response>,
}

impl Http {
    pub fn new(settings: Settings) -> Result<Self> {
        let base = Url::parse(&settings.base_url)
            .map_err(|_| Error::Invalid("the base URL is not a full address".to_owned()))?;
        if !matches!(base.scheme(), "http" | "https") {
            return Err(Error::Invalid(
                "the base URL is not http or https".to_owned(),
            ));
        }
        let mut headers = HeaderMap::new();
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/json, */*;q=0.5"),
        );
        headers.insert(USER_AGENT, HeaderValue::from_static(AGENT));
        for (name, value) in &settings.headers {
            headers.insert(sign::name(name)?, sign::value(value)?);
        }
        let tokens = Tokens::new(&settings, &base)?;
        let client = settings
            .client
            .redirect(Policy::custom(same_origin))
            .referer(false)
            .connect_timeout(settings.timeout)
            .read_timeout(settings.timeout)
            .build()?;
        Ok(Self(Arc::new(Inner {
            client,
            base,
            headers,
            credentials: settings.credentials,
            token_from: settings.token_from,
            signer: settings.signer,
            tokens,
            max_retries: settings.max_retries,
            idempotency_header: settings.idempotency_header,
        })))
    }

    /// Reads the answer as JSON.
    pub async fn json<T: DeserializeOwned>(&self, call: Call) -> Result<T> {
        values::read(&self.send(&call).await?.good()?.body)
    }

    /// Only checks that the call went well.
    pub async fn nothing(&self, call: Call) -> Result<()> {
        self.send(&call).await?.good().map(|_| ())
    }

    pub async fn text(&self, call: Call) -> Result<String> {
        let body = self.send(&call).await?.good()?.body;
        Ok(String::from_utf8_lossy(&body).into_owned())
    }

    pub async fn bytes(&self, call: Call) -> Result<Vec<u8>> {
        Ok(self.send(&call).await?.good()?.body)
    }

    /// Reads server-sent events as they come.
    pub async fn events<T: DeserializeOwned>(&self, call: Call) -> Result<Events<T>> {
        let answer = self.repeat(&call, true).await?.good()?;
        Ok(Events::new(answer.rest))
    }

    /// A list whose next page is in the `Link` header.
    pub async fn page<T: DeserializeOwned>(&self, call: Call) -> Result<Page<T>> {
        Page::linked(self.clone(), call).await
    }

    /// A list whose next page starts after the last id of this one.
    pub async fn cursor<T: DeserializeOwned>(
        &self,
        call: Call,
        parameter: &'static str,
    ) -> Result<Page<T>> {
        Page::cursor(self.clone(), call, parameter).await
    }

    /// Sends a call, trying again when it is safe. It does not look at the status.
    pub async fn send(&self, call: &Call) -> Result<Answer> {
        self.repeat(call, false).await
    }
}

impl fmt::Debug for Http {
    /// Without the credentials.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let host = self.0.base.host_str();
        f.debug_struct("Http")
            .field("host", &host)
            .finish_non_exhaustive()
    }
}

impl Answer {
    /// Reads the whole body, unless it is a good answer that comes in pieces.
    async fn read(mut response: Response, is_stream: bool) -> reqwest::Result<Self> {
        let mut answer = Self {
            status: response.status(),
            headers: std::mem::take(response.headers_mut()),
            url: response.url().clone(),
            body: Vec::new(),
            rest: None,
        };
        if is_stream && answer.status.is_success() {
            answer.rest = Some(response);
        } else {
            answer.body = response.bytes().await?.into();
        }
        Ok(answer)
    }

    /// The same answer, or an error when its status is one.
    pub fn good(self) -> Result<Self> {
        if self.status.is_success() {
            return Ok(self);
        }
        Err(ApiError::new(self.status, self.headers, &self.body).into())
    }
}

/// The credential must not reach another host, in whatever header it travels.
fn same_origin(attempt: Attempt<'_>) -> Action {
    let previous = attempt.previous();
    let is_same = previous
        .last()
        .is_some_and(|url| url.origin() == attempt.url().origin());
    if is_same && previous.len() <= MAX_REDIRECTS {
        attempt.follow()
    } else {
        attempt.stop()
    }
}
