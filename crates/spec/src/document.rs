use std::{fs, io::Read, path::Path};

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// How many `$ref` may point to another `$ref` before it counts as a loop.
const MAX_HOPS: usize = 32;

/// A parsed OpenAPI document that resolves its own references.
#[derive(Debug, Clone)]
pub struct Document {
    root: Value,
}

impl Document {
    /// Reads a JSON or YAML file, or standard input when `path` is `-`.
    pub fn read(path: &Path) -> Result<Self> {
        let text = if path.as_os_str() == "-" {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text)?;
            text
        } else {
            fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?
        };
        Self::parse(&text).with_context(|| format!("cannot use {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim_start_matches('\u{feff}');
        let root: Value = if text.trim_start().starts_with('{') {
            serde_json::from_str(text).context("the document is not valid JSON")?
        } else {
            yaml(text).context("the document is not valid YAML")?
        };
        Self::from_value(root)
    }

    pub fn from_value(root: Value) -> Result<Self> {
        match root.get("openapi").and_then(Value::as_str) {
            Some(version) if version.starts_with("3.") => Ok(Self { root }),
            Some(version) => bail!("OpenAPI {version} is not supported, only 3.x"),
            None if root.get("swagger").is_some() => {
                bail!("Swagger 2.0 is not supported: convert it to OpenAPI 3 first")
            }
            None => bail!("this is not an OpenAPI document: it has no `openapi` field"),
        }
    }

    pub fn root(&self) -> &Value {
        &self.root
    }

    /// Follows `$ref` until it reaches a definition.
    pub fn resolve<'a>(&'a self, mut value: &'a Value) -> Result<&'a Value> {
        for _ in 0..MAX_HOPS {
            let Some(reference) = value.get("$ref").and_then(Value::as_str) else {
                return Ok(value);
            };
            value = self.lookup(reference)?;
        }
        bail!("a $ref points back to itself")
    }

    /// A definition by its key in `components/schemas`.
    pub fn component(&self, name: &str) -> Option<&Value> {
        self.root.pointer("/components/schemas")?.get(name)
    }

    /// Finds a reference such as `#/components/schemas/Pet`. Other files and
    /// URLs are refused: the document must not decide what this machine reads.
    pub fn lookup(&self, reference: &str) -> Result<&Value> {
        let Some(pointer) = reference.strip_prefix('#') else {
            bail!("{reference}: references to other files or URLs are not supported; bundle first")
        };
        self.root
            .pointer(&percent_decode(pointer))
            .with_context(|| format!("{reference} does not exist in the document"))
    }
}

/// JSON pointers in a `$ref` are URI fragments, so `{` may come as `%7B`.
fn percent_decode(text: &str) -> String {
    let mut bytes = text.bytes();
    let mut out = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        let decoded = (byte == b'%')
            .then(|| {
                let mut ahead = bytes.clone();
                let high = char::from(ahead.next()?).to_digit(16)?;
                let low = char::from(ahead.next()?).to_digit(16)?;
                bytes = ahead;
                u8::try_from(high * 16 + low).ok()
            })
            .flatten();
        out.push(decoded.unwrap_or(byte));
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The limits of the reader grow with the document, so that a large one fits. What a small
/// text can multiply, its aliases, keeps the limits of the library.
fn yaml(text: &str) -> Result<Value> {
    let usual = serde_saphyr::Budget::default();
    let options = serde_saphyr::options! {
        budget: serde_saphyr::budget! {
            max_events: usual.max_events.max(text.len()),
            max_nodes: usual.max_nodes.max(text.len()),
            max_total_scalar_bytes: usual.max_total_scalar_bytes.max(text.len()),
        },
        // OpenAPI is YAML 1.2, where `on` and `no` are text.
        strict_booleans: true,
        allow_numeric_underscores: false,
    };
    Ok(serde_saphyr::from_str_with_options(text, options)?)
}
