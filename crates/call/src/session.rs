//! The token of a person, in a file that only they can read.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use abracadapi_plan::variable;
use anyhow::{Context, Result};
use reqwest::Url;
use serde_json::{Value, json};

/// How long a token serves when the server does not say it.
const DEFAULT_LIFE: u64 = 300;

#[derive(Debug, Clone, Default)]
pub struct Session {
    file: PathBuf,
    /// The only place where the token is sent: another document may use the same name.
    pub(crate) origin: String,
    pub(crate) token_url: String,
    pub(crate) client_id: String,
    pub(crate) token: String,
    /// Changes an old token for a new one. Not every server gives it.
    pub(crate) refresh: Option<String>,
    /// In seconds since 1970.
    pub(crate) end: u64,
}

impl Session {
    pub(crate) fn new(name: &str, base: &Url, token_url: &Url, client_id: &str) -> Result<Self> {
        Ok(Self {
            file: file(name)?,
            origin: base.origin().ascii_serialization(),
            token_url: token_url.to_string(),
            client_id: client_id.to_owned(),
            ..Self::default()
        })
    }

    /// The one that a login left, if there is one.
    pub fn read(name: &str) -> Option<Self> {
        let file = file(name).ok()?;
        let all: Value = serde_json::from_str(&fs::read_to_string(&file).ok()?).ok()?;
        let text = |key: &str| all.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            file,
            origin: text("origin")?,
            token_url: text("token_url")?,
            client_id: text("client_id")?,
            token: text("access_token")?,
            refresh: text("refresh_token"),
            end: all.get("expires_at").and_then(Value::as_u64).unwrap_or_default(),
        })
    }

    /// The same one as it is now: another program may have changed its token.
    pub(crate) fn reload(&mut self) {
        let name = self.file.file_stem().and_then(|name| name.to_str()).map(str::to_owned);
        let new = name.and_then(|name| Self::read(&name));
        *self = new.filter(|new| new.origin == self.origin).unwrap_or_else(|| self.clone());
    }

    /// Forgets the token. Says whether there was one.
    pub fn remove(name: &str) -> Result<bool> {
        let file = file(name)?;
        let is_there = file.exists();
        if is_there {
            fs::remove_file(&file).with_context(|| format!("cannot delete {}", file.display()))?;
        }
        Ok(is_there)
    }

    /// Takes the answer of the server of tokens, and keeps it in the file.
    pub(crate) fn save(&mut self, answer: &Value) -> Result<()> {
        let text = |key: &str| answer.get(key).and_then(Value::as_str).map(str::to_owned);
        self.token = text("access_token").context("the server of tokens did not give one")?;
        // Some servers give the next one only when it changes.
        self.refresh = text("refresh_token").or(self.refresh.take());
        let life = answer.get("expires_in").and_then(Value::as_u64).unwrap_or(DEFAULT_LIFE);
        self.end = now().saturating_add(life);
        let folder = self.file.parent().context("there is no folder for the login")?;
        fs::create_dir_all(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
        // It is born readable only by the person, and takes the place of the old one at once.
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        let all = json!({
            "origin": self.origin, "token_url": self.token_url, "client_id": self.client_id,
            "access_token": self.token, "refresh_token": self.refresh, "expires_at": self.end,
        });
        writeln!(file, "{all:#}")?;
        file.persist(&self.file)
            .with_context(|| format!("cannot write {}", self.file.display()))?;
        Ok(())
    }

    pub fn file(&self) -> &Path {
        &self.file
    }
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|time| time.as_secs()).unwrap_or_default()
}

/// The name has only letters, numbers and `_`, so it cannot be a path.
fn file(name: &str) -> Result<PathBuf> {
    let read = |name: &str| env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let folder = if cfg!(windows) { read("APPDATA") } else { read("XDG_CONFIG_HOME") };
    let folder = folder.or_else(|| Some(read("HOME")?.join(".config")));
    let folder = folder.context("there is no folder for the login: HOME is not set")?;
    let name = variable(name, "").trim_end_matches('_').to_lowercase();
    Ok(folder.join("abracadapi").join(format!("{name}.json")))
}
