//! Builds the request of a call, with its credentials.

use std::time::SystemTime;

use reqwest::{
    Request, RequestBuilder, Url,
    header::{AUTHORIZATION, CONTENT_TYPE, COOKIE, HeaderMap, HeaderName, HeaderValue},
};

use super::{Answer, Body, Call, Error, Http, Place, Result, values::Pairs};

impl Http {
    pub(super) async fn once(
        &self,
        call: &Call,
        fresh: Option<&(Place, String)>,
        is_stream: bool,
    ) -> Result<Answer> {
        let mut request = self.request(call, fresh)?.build()?;
        self.sign_aws(&mut request, fresh).await?;
        let response = self.0.client.execute(request).await?;
        Ok(Answer::read(response, is_stream).await?)
    }

    fn request(&self, call: &Call, fresh: Option<&(Place, String)>) -> Result<RequestBuilder> {
        let mut headers = self.0.headers.clone();
        for (key, text) in &call.headers {
            headers.insert(name(key)?, value(text)?);
        }
        let (mut query, mut cookies) = (call.query.clone(), call.cookies.clone());
        headers.extend(self.sign(fresh, &mut query, &mut cookies)?);
        if !cookies.is_empty() {
            let pairs = cookies.iter().map(|(key, text)| format!("{key}={text}"));
            let all = pairs.collect::<Vec<_>>().join("; ");
            headers.insert(COOKIE, hidden(&all)?);
        }
        let mut url = self.address(call)?;
        replace_query(&mut url, &query);
        let request = self.0.client.request(call.method.clone(), url);
        fill(request.headers(headers), &call.body)
    }

    async fn sign_aws(&self, request: &mut Request, fresh: Option<&(Place, String)>) -> Result<()> {
        let Some(signer) = self.0.signer else {
            return Ok(());
        };
        let own = self.0.credentials.iter();
        let own = own.map(|one| (one.place, one.secret.as_deref()));
        let fresh = fresh.map(|(place, secret)| (*place, Some(secret.as_str())));
        for (place, secret) in fresh.into_iter().chain(own) {
            if let Place::Aws(service) = place {
                let signed = signer(request, service, secret, SystemTime::now()).await;
                return signed.map_err(|reason| Error::Invalid(reason.to_owned()));
            }
        }
        Ok(())
    }

    /// Puts each credential in its place; `fresh` goes before the others.
    fn sign(
        &self,
        fresh: Option<&(Place, String)>,
        query: &mut Pairs,
        cookies: &mut Pairs,
    ) -> Result<HeaderMap> {
        let own = self.0.credentials.iter();
        let own = own.filter_map(|one| Some((one.place, one.secret.as_ref()?)));
        let fresh = fresh.map(|(place, secret)| (*place, secret));
        let mut headers = HeaderMap::new();
        for (place, secret) in fresh.into_iter().chain(own) {
            let (key, value) = match place {
                Place::Query(key) => {
                    query.push((key.to_owned(), secret.clone()));
                    continue;
                }
                Place::Cookie(key) => {
                    cookies.push((key.to_owned(), secret.clone()));
                    continue;
                }
                Place::Aws(_) => continue,
                Place::Header(key) => (name(key)?, hidden(secret)?),
                Place::Bearer => (AUTHORIZATION, hidden(&bearer(secret))?),
                Place::Basic => (AUTHORIZATION, self.basic(secret)?),
            };
            // When two use the same header, the first wins.
            headers.entry(key).or_insert(value);
        }
        Ok(headers)
    }

    /// `user:password`, as the HTTP library writes it.
    fn basic(&self, secret: &str) -> Result<HeaderValue> {
        let (user, password) = secret.split_once(':').unwrap_or((secret, ""));
        let request = self.0.client.get(self.0.base.clone());
        let mut request = request.basic_auth(user, Some(password)).build()?;
        let value = request.headers_mut().remove(AUTHORIZATION);
        value.ok_or_else(|| Error::Invalid("the user and password cannot be sent".to_owned()))
    }

    fn address(&self, call: &Call) -> Result<Url> {
        if let Some(url) = &call.url {
            return Ok(url.clone());
        }
        let base = self.0.base.as_str().trim_end_matches('/');
        Url::parse(&format!("{base}{}", call.path))
            .map_err(|_| Error::Invalid(format!("{} is not a path", call.path)))
    }
}

fn fill(request: RequestBuilder, body: &Body) -> Result<RequestBuilder> {
    Ok(match body {
        Body::None => request,
        Body::Bytes {
            content_type,
            bytes,
        } => request
            .header(CONTENT_TYPE, content_type)
            .body(bytes.clone()),
        Body::Form(form) => request.multipart(form.write()?),
    })
}

/// Adds the pairs, which take the place of those with the same name.
fn replace_query(url: &mut Url, new: &Pairs) {
    if new.is_empty() {
        return;
    }
    let old = url.query_pairs().into_owned();
    let is_kept = |(key, _): &(String, String)| new.iter().all(|(name, _)| name != key);
    let kept: Pairs = old.filter(is_kept).collect();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(kept.iter().chain(new));
}

/// Some documents ask for the word too, so people paste it.
fn bearer(secret: &str) -> String {
    match secret.split_at_checked("bearer ".len()) {
        Some((word, token)) if word.eq_ignore_ascii_case("bearer ") => format!("Bearer {token}"),
        _ => format!("Bearer {secret}"),
    }
}

pub(super) fn name(text: &str) -> Result<HeaderName> {
    let name = text.parse();
    name.map_err(|_| Error::Invalid(format!("{text:?} cannot be the name of a header")))
}

pub(super) fn value(text: &str) -> Result<HeaderValue> {
    let value = HeaderValue::from_str(text);
    // Without the value, because it may be a credential.
    value
        .map_err(|_| Error::Invalid("a value has characters that a header cannot carry".to_owned()))
}

/// A value that the logs of the HTTP library do not show.
fn hidden(text: &str) -> Result<HeaderValue> {
    let mut value = value(text)?;
    value.set_sensitive(true);
    Ok(value)
}
