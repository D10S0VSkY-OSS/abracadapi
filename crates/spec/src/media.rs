use anyhow::Result;
use serde_json::Value;

use crate::Document;

/// Documents write it for JSON when nobody chose a type.
const ANYTHING: &str = "*/*";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    Json,
    /// `application/x-www-form-urlencoded`, nested values as `a[b]=1`
    Form,
    Multipart,
    /// Sent as it comes
    Raw,
}

#[derive(Debug, Clone)]
pub struct Body {
    pub kind: BodyKind,
    pub content_type: String,
    pub required: bool,
    pub schema: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyKind {
    Json,
    /// `text/event-stream`
    Events,
    Text,
    Binary,
    Empty,
}

/// What a successful call returns.
#[derive(Debug, Clone)]
pub struct Reply {
    pub kind: ReplyKind,
    pub schema: Value,
    /// Also answers with server-sent events when asked to.
    pub can_stream: bool,
}

impl Body {
    pub(crate) fn read(doc: &Document, operation: &Value) -> Result<Option<Self>> {
        let Some(body) = operation.get("requestBody") else { return Ok(None) };
        let body = doc.resolve(body)?;
        // A merge patch takes the fields to change, so it goes before the other patches.
        let is_merge = |name: &str| essence(name) == "application/merge-patch+json";
        let order = [is_plain_json, is_merge, is_json, is_form, is_multipart, |_: &str| true];
        let Some((mut content_type, schema)) = pick(body, &order) else { return Ok(None) };
        if content_type == ANYTHING {
            content_type = "application/json".to_owned();
        }
        let kind = match content_type.as_str() {
            name if is_json(name) => BodyKind::Json,
            name if is_form(name) => BodyKind::Form,
            name if is_multipart(name) => BodyKind::Multipart,
            _ => BodyKind::Raw,
        };
        let required = body.get("required").and_then(Value::as_bool).unwrap_or(false);
        // Some documents give a body without fields to every GET.
        let empty = !required && is_empty_object(&schema);
        Ok((!empty).then_some(Self { kind, content_type, required, schema }))
    }
}

fn is_empty_object(schema: &Value) -> bool {
    let no_fields =
        schema.get("properties").and_then(Value::as_object).is_some_and(|p| p.is_empty());
    no_fields && schema.get("additionalProperties") == Some(&Value::Bool(false))
}

impl Reply {
    pub(crate) fn read(doc: &Document, operation: &Value) -> Result<Self> {
        let empty = Self { kind: ReplyKind::Empty, schema: Value::Null, can_stream: false };
        let Some(replies) = operation.get("responses").and_then(Value::as_object) else {
            return Ok(empty);
        };
        let mut good: Vec<_> = replies.iter().filter(|(code, _)| code.starts_with('2')).collect();
        good.sort_by_key(|(code, _)| code.as_str());
        let resolved = good.into_iter().map(|(_, reply)| doc.resolve(reply));
        let resolved = resolved.collect::<Result<Vec<_>>>()?;
        let order = [is_json, is_events, is_text, |_: &str| true];
        let Some((content_type, schema)) = resolved.iter().find_map(|r| pick(r, &order)) else {
            return Ok(empty);
        };
        let kind = match content_type.as_str() {
            name if is_json(name) => ReplyKind::Json,
            name if is_events(name) => ReplyKind::Events,
            name if is_text(name) => ReplyKind::Text,
            _ => ReplyKind::Binary,
        };
        let can_stream = resolved.iter().any(|reply| pick(reply, &[is_events]).is_some());
        Ok(Self { kind, schema, can_stream })
    }
}

/// The first media type that the earliest test in `order` accepts.
fn pick(holder: &Value, order: &[fn(&str) -> bool]) -> Option<(String, Value)> {
    let content = holder.get("content")?.as_object()?;
    let found = order.iter().find_map(|test| content.iter().find(|(name, _)| test(name)));
    let (name, media) = found?;
    let schema = media.get("schema").cloned().unwrap_or(Value::Bool(true));
    Some((name.clone(), schema))
}

/// The media type without parameters such as `; charset=utf-8`.
fn essence(name: &str) -> &str {
    name.split(';').next().unwrap_or(name).trim()
}

fn is_plain_json(name: &str) -> bool {
    essence(name) == "application/json"
}

fn is_json(name: &str) -> bool {
    let name = essence(name);
    name == "application/json" || name.ends_with("+json") || name == ANYTHING
}

fn is_form(name: &str) -> bool {
    essence(name) == "application/x-www-form-urlencoded"
}

fn is_multipart(name: &str) -> bool {
    essence(name).starts_with("multipart/")
}

fn is_events(name: &str) -> bool {
    essence(name) == "text/event-stream"
}

fn is_text(name: &str) -> bool {
    essence(name).starts_with("text/")
}
