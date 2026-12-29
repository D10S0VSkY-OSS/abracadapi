use std::collections::VecDeque;

use reqwest::{
    Method,
    header::{HeaderMap, LINK},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;

use super::{Answer, Call, Http, Result, Style, values};

/// A list that comes in pages. `next` goes through all of them:
///
/// ```ignore
/// while let Some(item) = page.next().await {
///     println!("{:?}", item?);
/// }
/// ```
pub struct Page<T> {
    /// The items of this page that `next` has not given yet.
    pub items: VecDeque<T>,
    http: Http,
    following: Option<Call>,
    /// The parameter with the last id, for the lists that go on from there.
    parameter: Option<&'static str>,
}

/// `{"data": [...], "has_more": true}`
#[derive(Deserialize)]
struct List<T> {
    data: VecDeque<T>,
    has_more: bool,
}

#[derive(Deserialize)]
struct Mark {
    id: Value,
}

impl<T: DeserializeOwned> Page<T> {
    pub(super) async fn linked(http: Http, call: Call) -> Result<Self> {
        let answer = http.send(&call).await?.good()?;
        Ok(Self {
            items: values::read(&answer.body)?,
            following: next_link(call, &answer),
            http,
            parameter: None,
        })
    }

    pub(super) async fn cursor(http: Http, call: Call, parameter: &'static str) -> Result<Self> {
        let answer = http.send(&call).await?.good()?;
        let list: List<T> = values::read(&answer.body)?;
        let following = match list.has_more {
            true => next_cursor(call, &answer, parameter)?,
            false => None,
        };
        Ok(Self {
            items: list.data,
            http,
            following,
            parameter: Some(parameter),
        })
    }

    /// The next item, from this page or from those that follow. After an error there
    /// is nothing more.
    pub async fn next(&mut self) -> Option<Result<T>> {
        loop {
            if let Some(item) = self.items.pop_front() {
                return Some(Ok(item));
            }
            match self.next_page().await? {
                Ok(page) => *self = page,
                Err(error) => return Some(Err(error)),
            }
        }
    }

    pub fn has_next_page(&self) -> bool {
        self.following.is_some()
    }

    /// The whole page that follows, only once.
    pub async fn next_page(&mut self) -> Option<Result<Self>> {
        let call = self.following.take()?;
        let http = self.http.clone();
        Some(match self.parameter {
            Some(parameter) => Self::cursor(http, call, parameter).await,
            None => Self::linked(http, call).await,
        })
    }
}

/// The page that the `Link` header announces, if it is on the same host: the
/// credential must not reach another one.
fn next_link(call: Call, answer: &Answer) -> Option<Call> {
    let url = answer.url.join(&link(&answer.headers)?).ok()?;
    let is_same = url.origin() == answer.url.origin();
    is_same.then(|| Call {
        method: Method::GET,
        query: Vec::new(),
        url: Some(url),
        ..call
    })
}

/// `<https://...>; rel="next"`
fn link(headers: &HeaderMap) -> Option<String> {
    let lines = headers.get_all(LINK).iter();
    let mut links = lines
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split('<'));
    links.find_map(|link| {
        let (url, rest) = link.split_once('>')?;
        let mut options = rest.split([';', ',']).filter_map(|one| one.split_once('='));
        let is_next = options.any(|(name, value)| {
            let mut words = value.trim().trim_matches('"').split_whitespace();
            name.trim().eq_ignore_ascii_case("rel") && words.any(|word| word == "next")
        });
        is_next.then(|| url.to_owned())
    })
}

/// The next page starts after the last id.
fn next_cursor(mut call: Call, answer: &Answer, parameter: &str) -> Result<Option<Call>> {
    let marks: List<Mark> = values::read(&answer.body)?;
    let Some(last) = marks.data.back() else {
        return Ok(None);
    };
    call.query
        .retain(|(name, _)| name != parameter && name != "ending_before");
    call.query(parameter, &last.id, Style::Repeat)?;
    Ok(Some(call))
}
