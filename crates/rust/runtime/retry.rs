//! Sends a call, and sends it again when that is safe.

use std::{
    borrow::Cow,
    hash::{BuildHasher, Hasher, RandomState},
    time::Duration,
};

use reqwest::{StatusCode, header::RETRY_AFTER};

use super::{Answer, Call, Error, Http, Place, Result, response};

const LONGEST_WAIT: Duration = Duration::from_secs(60);

impl Http {
    pub(super) async fn repeat(&self, call: &Call, is_stream: bool) -> Result<Answer> {
        let call = &*self.keyed(call);
        let mut attempt = 0;
        let mut is_renewed = false;
        loop {
            let fresh = self.fresh().await?;
            let sent = self.once(call, fresh.as_ref(), is_stream).await;
            if !is_renewed && self.is_forgotten(&sent, fresh.as_ref()).await {
                is_renewed = true;
                continue;
            }
            let Some(wait) = self.wait(call, attempt, &sent) else {
                sent.iter().for_each(response::keep);
                return sent;
            };
            tokio::time::sleep(wait).await;
            attempt += 1;
        }
    }

    /// The call with its key, which has to be the same in every attempt.
    fn keyed<'a>(&self, call: &'a Call) -> Cow<'a, Call> {
        let is_change = ["POST", "PATCH"].contains(&call.method.as_str());
        let general = self.0.idempotency_header.as_ref().filter(|_| is_change);
        let Some(name) = call.key.as_ref().or(general) else {
            return Cow::Borrowed(call);
        };
        let mut keyed = call.clone();
        keyed.key = Some(name.clone());
        let is_key = |(header, _): &(String, String)| header.eq_ignore_ascii_case(name);
        if !call.headers.iter().any(is_key) {
            keyed.headers.push((name.clone(), uuid()));
        }
        Cow::Owned(keyed)
    }

    /// A credential that changes: from a function of the person, or from OAuth.
    async fn fresh(&self) -> Result<Option<(Place, String)>> {
        if let Some(source) = &self.0.token_from {
            let token = source().await.map_err(Error::Token)?;
            let place = self.0.credentials.first().map(|one| one.place);
            return Ok(place.map(|place| (place, token)));
        }
        let Some(tokens) = &self.0.tokens else {
            return Ok(None);
        };
        let token = tokens.get(&self.0.client).await?;
        Ok(Some((Place::Bearer, token)))
    }

    /// The API may refuse a token of OAuth before the time that it said.
    async fn is_forgotten(&self, sent: &Result<Answer>, fresh: Option<&(Place, String)>) -> bool {
        let (Some(tokens), Some((_, token)), Ok(answer)) = (&self.0.tokens, fresh, sent) else {
            return false;
        };
        let is_refused = answer.status == StatusCode::UNAUTHORIZED;
        if is_refused {
            tokens.forget(token).await;
        }
        is_refused
    }

    /// How long to wait before trying again, or `None` to give up.
    fn wait(&self, call: &Call, attempt: u32, sent: &Result<Answer>) -> Option<Duration> {
        if attempt >= self.0.max_retries {
            return None;
        }
        let answer = match sent {
            Ok(answer) => answer,
            Err(Error::Connection(_)) if is_repeatable(call) => {
                return Some(backoff(attempt));
            }
            Err(_) => return None,
        };
        let is_safe = is_repeatable(call) || answer.status.as_u16() == 429;
        if !is_safe || !matches!(answer.status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504) {
            return None;
        }
        let asked = answer.headers.get(RETRY_AFTER);
        let seconds = asked.and_then(|value| value.to_str().ok()?.trim().parse().ok());
        match seconds.and_then(|seconds| Duration::try_from_secs_f64(seconds).ok()) {
            Some(asked) => Some(asked).filter(|asked| *asked <= LONGEST_WAIT),
            None => Some(backoff(attempt)),
        }
    }
}

fn is_repeatable(call: &Call) -> bool {
    let is_safe = ["GET", "HEAD", "OPTIONS", "PUT", "DELETE"].contains(&call.method.as_str());
    is_safe || call.key.is_some()
}

/// Each new state of the standard library has its own random keys.
fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// It only has to be different each time: it is not a secret.
fn uuid() -> String {
    let (one, two) = (random(), random());
    format!(
        "{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}",
        one >> 32,
        one >> 16 & 0xffff,
        one & 0xfff,
        two >> 48 & 0xfff,
        two & 0xffff_ffff_ffff
    )
}

/// Half a second, then twice as much each time, a bit more or less so that many
/// clients do not come back together.
fn backoff(attempt: u32) -> Duration {
    let base = 500 << attempt.min(4);
    Duration::from_millis(base * (750 + random() % 500) / 1000)
}
