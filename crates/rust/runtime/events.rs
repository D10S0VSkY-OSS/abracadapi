use std::marker::PhantomData;

use reqwest::Response;
use serde::de::DeserializeOwned;

use super::{Result, values};

/// Server-sent events, one by one:
///
/// ```ignore
/// while let Some(event) = events.next().await {
///     println!("{:?}", event?);
/// }
/// ```
pub struct Events<T> {
    response: Option<Response>,
    lines: Lines,
    kind: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned> Events<T> {
    pub(super) fn new(response: Option<Response>) -> Self {
        Self {
            response,
            lines: Lines::default(),
            kind: PhantomData,
        }
    }

    /// The next event, or `None` at the end.
    pub async fn next(&mut self) -> Option<Result<T>> {
        loop {
            if let Some(data) = self.lines.event() {
                return Some(values::read(&data));
            }
            match self.response.as_mut()?.chunk().await {
                Ok(Some(chunk)) => self.lines.add(&chunk),
                Ok(None) => self.response = None,
                Err(error) => {
                    self.response = None;
                    return Some(Err(error.into()));
                }
            }
        }
    }
}

/// Joins the lines of a stream into the data of each event.
#[derive(Default)]
struct Lines {
    buffer: Vec<u8>,
    /// Where the line that is still to be read starts.
    start: usize,
    /// Up to where there is no end of line.
    seen: usize,
    data: Vec<u8>,
}

impl Lines {
    fn add(&mut self, chunk: &[u8]) {
        self.buffer.drain(..self.start);
        self.seen -= self.start;
        self.start = 0;
        self.buffer.extend_from_slice(chunk);
    }

    /// The data of the next event, if it is whole.
    fn event(&mut self) -> Option<Vec<u8>> {
        while let Some(line) = self.line() {
            if let Some(data) = line.strip_prefix(b"data:") {
                self.data.extend(data.strip_prefix(b" ").unwrap_or(data));
                self.data.push(b'\n');
            }
            if !line.is_empty() {
                continue;
            }
            let mut data = std::mem::take(&mut self.data);
            data.pop();
            // Several APIs close the stream with this word instead of an event.
            if !data.is_empty() && data != b"[DONE]" {
                return Some(data);
            }
        }
        None
    }

    fn line(&mut self) -> Option<Vec<u8>> {
        let new = self.buffer.get(self.seen..)?;
        let Some(length) = new.iter().position(|byte| *byte == b'\n') else {
            self.seen = self.buffer.len();
            return None;
        };
        let end = self.seen + length;
        let line = self.buffer.get(self.start..end)?;
        let line = line.strip_suffix(b"\r").unwrap_or(line).to_vec();
        self.start = end + 1;
        self.seen = self.start;
        Some(line)
    }
}
