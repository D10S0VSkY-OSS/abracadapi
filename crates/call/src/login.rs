//! Gets the token of a person with a browser, and keeps it.

use std::time::Duration;

use abracadapi_spec::Login;
use anyhow::{Context, Error, Result};
use reqwest::{Client, Url, redirect::Policy};

use crate::{
    flow::{Places, Program, Waiting},
    session::Session,
};

/// A program that asks for the token of a person.
pub struct Asking {
    /// What starts the variables. It is also the name of the login.
    pub name: String,
    pub base_url: String,
    pub client_id: String,
    /// Programs that a person installs have none.
    pub client_secret: Option<String>,
    /// Separated by spaces.
    pub scopes: String,
    /// More values for the page, as in `audience=shop`.
    pub more: Vec<(String, String)>,
    /// Zero takes any that is free.
    pub port: u16,
}

/// Waits until the person says yes. `show` gets the address of the page.
pub fn login(how: &Login, asking: &Asking, show: impl FnOnce(&Url)) -> Result<Session> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(ask(how, asking, show))
}

async fn ask(how: &Login, asking: &Asking, show: impl FnOnce(&Url)) -> Result<Session> {
    let base = Url::parse(&asking.base_url).context("the address of the API is not a full URL")?;
    let client = Client::builder()
        .user_agent(concat!("abracadapi/", env!("CARGO_PKG_VERSION")))
        // A code or a secret never follows a redirect to another host.
        .redirect(Policy::none())
        .timeout(Duration::from_secs(60))
        .build()?;
    let [authorization, token, discovery] = how.places();
    let places = Places { authorization, token, discovery };
    let (page, token_url) = places.find(&client, &base).await.map_err(Error::msg)?;
    let mut session = Session::new(&asking.name, &base, &token_url, &asking.client_id)?;
    let waiting = Waiting::start(asking.port).await.map_err(Error::msg)?;
    let is_open_id = asking.scopes.is_empty() && !discovery.is_empty();
    let scopes = if is_open_id { "openid" } else { &asking.scopes };
    show(&waiting.page(page, &asking.client_id, scopes, &asking.more));
    let program = Program { id: &asking.client_id, secret: asking.client_secret.as_deref() };
    let answer = waiting.finish(&client, &token_url, program).await;
    session.save(&answer.map_err(Error::msg)?)?;
    Ok(session)
}
