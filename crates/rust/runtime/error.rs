//! What can go wrong in a call.

use std::{error::Error as StdError, fmt};

use reqwest::{StatusCode, header::HeaderMap};
use serde_json::Value;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Any error, such as those of the function that gives a token.
pub type BoxError = Box<dyn StdError + Send + Sync>;

#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The API answered with an error status.
    Api(Box<ApiError>),
    /// The API could not be reached, or did not answer in time.
    Connection(reqwest::Error),
    /// The API answered something that its document does not describe.
    Reply { reason: String, body: String },
    /// A setting or a value that cannot be sent.
    Invalid(String),
    /// The function that gives the token failed.
    Token(BoxError),
}

/// An answer with an error status.
#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// The JSON of the answer, or its text when it is something else.
    pub body: Value,
}

impl Error {
    /// The error status that the API answered with.
    pub fn status(&self) -> Option<StatusCode> {
        match self {
            Self::Api(error) => Some(error.status),
            _ => None,
        }
    }

    /// 400 or 422: the values of the call are not valid.
    pub fn is_bad_request(&self) -> bool {
        self.has(&[400, 422])
    }

    /// 401: the credential is missing or not valid.
    pub fn is_not_authenticated(&self) -> bool {
        self.has(&[401])
    }

    /// 403: the credential does not give access.
    pub fn is_not_allowed(&self) -> bool {
        self.has(&[403])
    }

    /// 404
    pub fn is_not_found(&self) -> bool {
        self.has(&[404])
    }

    /// 409
    pub fn is_conflict(&self) -> bool {
        self.has(&[409])
    }

    /// 429, after the retries.
    pub fn is_too_many_requests(&self) -> bool {
        self.has(&[429])
    }

    /// 500 or higher.
    pub fn is_server_error(&self) -> bool {
        self.status().is_some_and(|status| status.is_server_error())
    }

    fn has(&self, statuses: &[u16]) -> bool {
        let status = self.status();
        status.is_some_and(|status| statuses.contains(&status.as_u16()))
    }
}

impl ApiError {
    pub(super) fn new(status: StatusCode, headers: HeaderMap, body: &[u8]) -> Self {
        let text = || Value::String(String::from_utf8_lossy(body).into_owned());
        Self {
            status,
            headers,
            body: serde_json::from_slice(body).unwrap_or_else(|_| text()),
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let body: String = self.body.to_string().chars().take(500).collect();
        write!(f, "HTTP {}: {body}", self.status.as_u16())
    }
}

impl StdError for ApiError {}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Api(error) => error.fmt(f),
            Self::Connection(error) => write!(f, "the API did not answer: {}", causes(error)),
            Self::Reply { reason, .. } => {
                write!(f, "the answer is not as documented: {reason}")
            }
            Self::Invalid(reason) => f.write_str(reason),
            Self::Token(error) => write!(f, "there is no token: {error}"),
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Connection(error) => error.source(),
            Self::Token(error) => error.source(),
            _ => None,
        }
    }
}

impl From<ApiError> for Error {
    fn from(error: ApiError) -> Self {
        Self::Api(Box::new(error))
    }
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        // The address may carry a credential.
        let error = error.without_url();
        if error.is_builder() {
            Self::Invalid(causes(&error))
        } else {
            Self::Connection(error)
        }
    }
}

/// The error and what caused it, which is what helps: `connection refused`.
fn causes(error: &dyn StdError) -> String {
    let mut text = error.to_string();
    let mut next = error.source();
    while let Some(cause) = next {
        text = format!("{text}: {cause}");
        next = cause.source();
    }
    text
}
