// Signs a request as AWS asks for, with the version 4 of its signature.

use std::{
    collections::BTreeMap,
    env,
    fmt::Write,
    pin::Pin,
    time::{SystemTime, UNIX_EPOCH},
};

use aws_lc_rs::{digest, hmac};
use reqwest::{
    Request, Response, Url,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderName, HeaderValue},
};

const DATE: HeaderName = HeaderName::from_static("x-amz-date");
const CONTENT: HeaderName = HeaderName::from_static("x-amz-content-sha256");
const TOKEN: HeaderName = HeaderName::from_static("x-amz-security-token");

type Signing<'a> = Pin<Box<dyn Future<Output = Result<(), &'static str>> + Send + 'a>>;

/// `secret` is `KEY_ID:SECRET`, with `:SESSION_TOKEN` when there is one. Without it, the
/// variables of AWS are used, and without them the request goes as it is.
pub fn sign<'a>(
    request: &'a mut Request,
    service: &'a str,
    secret: Option<&'a str>,
    now: SystemTime,
) -> Signing<'a> {
    Box::pin(async move {
        let secret = secret.map(str::to_owned).or_else(from_env);
        match secret.filter(|_| !request.headers().contains_key(AUTHORIZATION)) {
            Some(secret) => {
                let payload = whole(request).await?;
                write(request, service, &secret, now, &payload)
            }
            None => Ok(()),
        }
    })
}

/// The hash of the body. A form is written while it is sent, so it is written here first.
async fn whole(request: &mut Request) -> Result<String, &'static str> {
    let Some(body) = request.body_mut().take() else {
        return Ok(hash(&[]));
    };
    let bytes = Response::from(http::Response::new(body)).bytes().await;
    let bytes = bytes.map_err(|_| "the body cannot be read, and it has to be signed")?;
    let payload = hash(&bytes);
    *request.body_mut() = Some(bytes.into());
    Ok(payload)
}

fn write(
    request: &mut Request,
    service: &str,
    secret: &str,
    now: SystemTime,
    payload: &str,
) -> Result<(), &'static str> {
    let mut parts = secret.splitn(3, ':');
    let (Some(id), Some(key)) = (parts.next(), parts.next()) else {
        return Err("a credential of AWS is KEY_ID:SECRET, with :SESSION_TOKEN if it has one");
    };
    let time = stamp(now);
    let mut add = |name, text: &str| -> Result<(), &'static str> {
        let value = HeaderValue::from_str(text);
        let mut value = value.map_err(|_| "a credential of AWS has odd characters")?;
        value.set_sensitive(name == TOKEN);
        request.headers_mut().insert(name, value);
        Ok(())
    };
    add(DATE, &time)?;
    if let Some(token) = parts.next().filter(|token| !token.is_empty()) {
        add(TOKEN, token)?;
    }
    if service == "s3" {
        add(CONTENT, payload)?;
    }

    let query = query(request.url());
    // What is sent is what is signed.
    request
        .url_mut()
        .set_query(Some(&query).filter(|query| !query.is_empty()).map(|x| &**x));
    let (names, text) = summary(request, service, &query, payload);
    let (scope, signature) = seal(key, &time, &region(request.url()), service, &text);
    let value = format!(
        "AWS4-HMAC-SHA256 Credential={id}/{scope}, SignedHeaders={names}, Signature={signature}"
    );
    let value = HeaderValue::from_str(&value);
    let mut value = value.map_err(|_| "a credential of AWS has odd characters")?;
    value.set_sensitive(true);
    request.headers_mut().insert(AUTHORIZATION, value);
    Ok(())
}

/// The request as text, after the names of the headers that it has.
fn summary(request: &Request, service: &str, query: &str, payload: &str) -> (String, String) {
    let headers = headers(request);
    let names = headers.keys().cloned().collect::<Vec<_>>().join(";");
    let lines: String = headers
        .iter()
        .map(|(key, value)| format!("{key}:{value}\n"))
        .collect();
    // The path is written twice, except in S3.
    let kept = if service == "s3" { "/%" } else { "/" };
    let path = encode(request.url().path(), kept);
    let method = request.method();
    let text = format!("{method}\n{path}\n{query}\n{lines}\n{names}\n{payload}");
    (names, text)
}

/// The signature of a text, after the day and the service that it is for.
fn seal(key: &str, time: &str, region: &str, service: &str, text: &str) -> (String, String) {
    let day = time.split('T').next().unwrap_or_default();
    let scope = format!("{day}/{region}/{service}/aws4_request");
    let hash = hash(text.as_bytes());
    let text = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{hash}");
    let first = format!("AWS4{key}").into_bytes();
    let steps = [day, region, service, "aws4_request", &text];
    let code = steps
        .into_iter()
        .fold(first, |key, step| code(&key, step.as_bytes()));
    (scope, hex(&code))
}

/// The credential that the tools of AWS use.
pub fn from_env() -> Option<String> {
    let id = read("AWS_ACCESS_KEY_ID")?;
    let key = read("AWS_SECRET_ACCESS_KEY")?;
    let token = read("AWS_SESSION_TOKEN").unwrap_or_default();
    Some(format!("{id}:{key}:{token}"))
}

fn read(name: &str) -> Option<String> {
    env::var(name).ok().filter(|text| !text.is_empty())
}

/// The one in the address, or that of the person. The addresses of AWS without one are global.
fn region(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    if let Some(region) = host.split('.').find(|label| is_region(label)) {
        return region.to_owned();
    }
    let given = || read("AWS_REGION").or_else(|| read("AWS_DEFAULT_REGION"));
    let given = if host.ends_with(".amazonaws.com") {
        None
    } else {
        given()
    };
    given.unwrap_or_else(|| "us-east-1".to_owned())
}

/// `eu-west-1`
fn is_region(label: &str) -> bool {
    let Some((start, end)) = label.rsplit_once('-') else {
        return false;
    };
    let is_number = !end.is_empty() && end.chars().all(|c| c.is_ascii_digit());
    is_number && start.contains('-') && !start.contains(|c: char| c.is_ascii_digit())
}

fn query(url: &Url) -> String {
    let pairs = url.query_pairs();
    let mut all: Vec<_> = pairs
        .map(|(name, value)| (encode(&name, ""), encode(&value, "")))
        .collect();
    all.sort();
    let all = all.iter().map(|(name, value)| format!("{name}={value}"));
    all.collect::<Vec<_>>().join("&")
}

/// Those that are signed: a proxy may change any other.
fn headers(request: &Request) -> BTreeMap<String, String> {
    let url = request.url();
    let port = url
        .port()
        .map(|port| format!(":{port}"))
        .unwrap_or_default();
    let host = format!("{}{port}", url.host_str().unwrap_or_default());
    let mut all = BTreeMap::from([("host".to_owned(), host)]);
    for (name, value) in request.headers() {
        if name == CONTENT_TYPE || name.as_str().starts_with("x-amz-") {
            let value = String::from_utf8_lossy(value.as_bytes());
            let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
            all.insert(name.to_string(), value);
        }
    }
    all
}

fn encode(text: &str, kept: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        let c = char::from(byte);
        if c.is_ascii_alphanumeric() || "-_.~".contains(c) || kept.contains(c) {
            out.push(c);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn hash(data: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, data).as_ref())
}

fn code(key: &[u8], data: &[u8]) -> Vec<u8> {
    let key = hmac::Key::new(hmac::HMAC_SHA256, key);
    hmac::sign(&key, data).as_ref().to_vec()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `20260102T030405Z`
fn stamp(now: SystemTime) -> String {
    let seconds = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Years that start in March, so that the odd day is the last one.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + u64::from(month < 3);
    let (hour, minute, second) = (rest / 3_600, rest / 60 % 60, rest % 60);
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z")
}
