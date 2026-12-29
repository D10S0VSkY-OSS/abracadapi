use reqwest::{Method, Url};
use serde::Serialize;

use super::{
    Error, Form, Result, Style,
    values::{self, Pairs},
};

/// One operation with its values.
#[derive(Clone, Debug)]
pub struct Call {
    pub method: Method,
    pub path: String,
    pub query: Pairs,
    pub headers: Pairs,
    pub cookies: Pairs,
    pub body: Body,
    /// The whole address, for the next page of a list.
    pub(super) url: Option<Url>,
    /// The header with the key that lets the API know a call that it has already done.
    pub(super) key: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Body {
    None,
    Bytes {
        content_type: String,
        bytes: Vec<u8>,
    },
    Form(Form),
}

impl Call {
    /// `path` goes after the base URL.
    pub fn new(method: Method, path: impl Into<String>) -> Self {
        Self {
            method,
            path: path.into(),
            query: Vec::new(),
            headers: Vec::new(),
            cookies: Vec::new(),
            body: Body::None,
            url: None,
            key: None,
        }
    }

    /// Adds a value to the query. `None` is not sent.
    pub fn query(&mut self, name: &str, value: &impl Serialize, style: Style) -> Result<()> {
        self.query.extend(values::pairs(name, value, style)?);
        Ok(())
    }

    pub fn header(&mut self, name: &str, value: &impl Serialize, style: Style) -> Result<()> {
        self.headers.extend(values::pairs(name, value, style)?);
        Ok(())
    }

    pub fn cookie(&mut self, name: &str, value: &impl Serialize, style: Style) -> Result<()> {
        self.cookies.extend(values::pairs(name, value, style)?);
        Ok(())
    }

    /// The call is safe to repeat, thanks to the key in this header. Without one, a random
    /// key is sent.
    pub fn idempotent(&mut self, header: &str) {
        self.key = Some(header.to_owned());
    }

    pub fn json(&mut self, body: &impl Serialize) -> Result<()> {
        self.json_as("application/json", body)
    }

    /// JSON with a type of its own, such as `application/merge-patch+json`.
    pub fn json_as(&mut self, content_type: &str, body: &impl Serialize) -> Result<()> {
        let bytes = serde_json::to_vec(body).map_err(|error| Error::Invalid(error.to_string()))?;
        self.raw(content_type, bytes);
        Ok(())
    }

    /// Takes the body out when it has no fields, for the calls that can go without it.
    pub fn drop_empty_body(&mut self) {
        if matches!(&self.body, Body::Bytes { bytes, .. } if bytes == b"{}") {
            self.body = Body::None;
        }
    }

    /// `a=1&b[c]=2`
    pub fn form(&mut self, body: &impl Serialize) -> Result<()> {
        let body = values::form_body(body)?;
        self.raw("application/x-www-form-urlencoded", body);
        Ok(())
    }

    /// A body that is sent as it comes.
    pub fn raw(&mut self, content_type: &str, body: impl Into<Vec<u8>>) {
        self.body = Body::Bytes {
            content_type: content_type.to_owned(),
            bytes: body.into(),
        };
    }

    pub fn multipart(&mut self, form: Form) {
        self.body = Body::Form(form);
    }
}
