use std::cell::RefCell;

use reqwest::{StatusCode, Url, header::HeaderMap};

use super::Answer;

/// What came with an answer, besides its content.
#[derive(Clone, Debug)]
pub struct Head {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// The address that answered, after the redirects.
    pub url: Url,
}

tokio::task_local! {
    static SEEN: RefCell<Option<Head>>;
}

/// Waits for a call and also gives its last response, even if the call ends in an error.
/// There is none when the API was not reached.
///
/// ```ignore
/// let (item, head) = with_response(client.items().get("1")).await;
/// ```
pub async fn with_response<F: Future>(call: F) -> (F::Output, Option<Head>) {
    let work = async {
        let output = call.await;
        (output, SEEN.with(RefCell::take))
    };
    SEEN.scope(RefCell::default(), work).await
}

pub(super) fn keep(answer: &Answer) {
    // Outside of `with_response`, nobody wants it.
    let _ = SEEN.try_with(|seen| {
        seen.replace(Some(Head {
            status: answer.status,
            headers: answer.headers.clone(),
            url: answer.url.clone(),
        }))
    });
}
