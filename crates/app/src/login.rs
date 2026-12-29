//! `login` and `logout`: the same in a generated program and in `abracadapi`.

use std::{
    env,
    process::{Command, Stdio},
};

use abracadapi_call::{Asking, Session};
use abracadapi_plan::variable;
use abracadapi_spec::{Api, Login};
use anyhow::{Context, Result, bail};
use clap::Args;

#[derive(Args)]
pub struct Options {
    /// What to ask for, separated by spaces
    #[arg(long)]
    pub scopes: Option<String>,
    /// The port of this machine that gets the answer, when the server only accepts one address:
    /// `http://127.0.0.1:PORT/callback` [default: any that is free]
    #[arg(long)]
    pub port: Option<u16>,
    /// One more value for the page, as in `audience=shop` (repeat it for more)
    #[arg(long, value_name = "NAME=VALUE")]
    pub param: Vec<String>,
    /// Only write the address of the page
    #[arg(long)]
    pub no_browser: bool,
}

/// Opens the page and waits for the person. Says where the login is.
pub fn login(api: &Api, name: &str, base_url: &str, options: &Options) -> Result<String> {
    let how = api.login.as_ref().context(
        "the document has no login with a browser (the flow authorizationCode, or openIdConnect)",
    )?;
    let read = |option: &str| env::var(variable(name, option)).ok().filter(|text| !text.is_empty());
    let id = variable(name, "client_id");
    let Some(client_id) = read("client_id") else {
        let mut help = format!(
            "put in {id} the identifier that the API gave to your application (and its secret, if \
             it has one, in {})",
            variable(name, "client_secret")
        );
        if let Login::Pages { scopes, .. } = how
            && !scopes.is_empty()
        {
            help.push_str(&format!("\nThe scopes that it knows: {}", scopes.join(" ")));
        }
        bail!(help);
    };
    let pair = |text: &String| {
        let (name, value) = text.split_once('=').context("--param is written as NAME=VALUE")?;
        Ok((name.to_owned(), value.to_owned()))
    };
    let asking = Asking {
        name: name.to_owned(),
        base_url: base_url.to_owned(),
        client_id,
        client_secret: read("client_secret"),
        scopes: options.scopes.clone().or_else(|| read("scopes")).unwrap_or_default(),
        more: options.param.iter().map(pair).collect::<Result<_>>()?,
        port: options.port.unwrap_or_default(),
    };
    let session = abracadapi_call::login(how, &asking, |page| {
        eprintln!("Say yes in this page:\n\n{page}\n");
        if !options.no_browser {
            open(page.as_str());
        }
    })?;
    Ok(format!("Ready. The login is in {}", session.file().display()))
}

pub fn logout(name: &str) -> Result<String> {
    let was_there = Session::remove(name)?;
    Ok(if was_there { "The login is forgotten" } else { "There was no login" }.to_owned())
}

/// The address is a parsed one, so it starts with `http`. Without a browser, the person has it on
/// the screen.
fn open(page: &str) {
    let mut command = match env::consts::OS {
        "macos" => Command::new("open"),
        "windows" => Command::new("rundll32"),
        _ => Command::new("xdg-open"),
    };
    if cfg!(windows) {
        command.arg("url.dll,FileProtocolHandler");
    }
    let quiet = command.arg(page).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let _ = quiet.spawn();
}
