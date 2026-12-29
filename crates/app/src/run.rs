use std::{
    ffi::OsString,
    fs,
    io::{IsTerminal, Write, stdout},
    process::ExitCode,
    time::Duration,
};

use abracadapi_call::{Answer, Arguments, BODY, Part, Payload, Request, Settings, Target};
use abracadapi_plan::Place;
use abracadapi_spec::{Api, BodyKind, ReplyKind};
use anyhow::{Context, Result, bail};
use clap::{ArgMatches, FromArgMatches};
use serde_json::{Map, Value};

use crate::{
    Embedded,
    command::{Entry, LOGIN, build, entries},
    login::{Options, login, logout},
    value,
};

/// Calls what the person asked for, and prints what the API says.
pub fn run(embedded: &mut Embedded, line: impl Iterator<Item = OsString>) -> Result<ExitCode> {
    let line: Vec<OsString> = line.collect();
    let (api, hidden) = embedded.api()?;
    let entries = entries(&api);
    let mut command = build(&api, &embedded.name, &entries, asked(&entries, &line));
    if hidden > 0 {
        let note = format!("{hidden} operations that write are not in this program");
        let help = command.get_after_help().map(ToString::to_string).unwrap_or_default();
        command = command.after_help(format!("{help}\n\n{note}"));
    }
    let given = command.clone().get_matches_from(line);
    let Some((group, inside)) = given.subcommand() else { bail!("no command") };
    if group == "completion" {
        let Some(shell) = inside.get_one::<clap_complete::Shell>("shell") else {
            bail!("no shell")
        };
        clap_complete::generate(*shell, &mut command, &embedded.name, &mut stdout());
        return Ok(ExitCode::SUCCESS);
    }
    if api.login.is_some() && LOGIN.contains(&group) {
        return session(&api, &embedded.name, group, inside);
    }
    let Some((name, inside)) = inside.subcommand() else { bail!("no command") };
    let entry = entries.iter().find(|entry| entry.group == group && entry.name == name);
    let entry = entry.context("no command")?;
    let request = request(&api, entry, inside)?;
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(call(&api, embedded, entry, &request, inside))
}

fn session(api: &Api, name: &str, command: &str, given: &ArgMatches) -> Result<ExitCode> {
    let text = if command == "logout" {
        logout(name)?
    } else {
        let base = given.get_one::<String>("base-url");
        let base = base.context("the API has no address: pass --base-url")?;
        login(api, name, base, &Options::from_arg_matches(given)?)?
    };
    println!("{text}");
    Ok(ExitCode::SUCCESS)
}

/// The command in the line. When there is none, every option is read.
fn asked<'a>(entries: &'a [Entry], line: &[OsString]) -> Option<(&'a str, &'a str)> {
    let words: Vec<&str> = line.iter().skip(1).filter_map(|word| word.to_str()).collect();
    if words.contains(&"completion") {
        return None;
    }
    let same = |entry: &&Entry| words.windows(2).any(|two| *two == [&entry.group, &entry.name]);
    let found = entries.iter().find(same);
    // An option between both words, or only a group: no command needs its options yet.
    let is_split = |entry: &&Entry| {
        words.contains(&entry.group.as_str()) && words.contains(&entry.name.as_str())
    };
    let found = found.or_else(|| entries.iter().find(is_split));
    Some(found.map_or(("", ""), |entry| (&entry.group, &entry.name)))
}

async fn call(
    api: &Api,
    embedded: &Embedded,
    entry: &Entry<'_>,
    request: &Request,
    given: &ArgMatches,
) -> Result<ExitCode> {
    let text = |name: &str| given.get_one::<String>(name).cloned();
    let mut settings = Settings::from_env(api, &embedded.name);
    settings.base_url = text("base-url").context("the API has no address: pass --base-url")?;
    settings.timeout = Duration::from_secs(given.get_one("timeout").copied().unwrap_or(60));
    settings.certificates = text("ca-cert")
        .map(|path| fs::read(&path).with_context(|| format!("cannot read {path}")))
        .transpose()?;
    let is_stream = entry.operation().reply.kind == ReplyKind::Events;
    settings.is_stream = is_stream;
    settings.headers = given.get_many("header").into_iter().flatten().cloned().collect();
    // Without OAuth the command has no such option.
    let scopes = api.oauth.as_ref().and_then(|_| text("scopes"));
    if let Some((grant, scopes)) = settings.grant.as_mut().zip(scopes) {
        grant.scopes = scopes;
    }
    let has_credentials = !settings.credentials.is_empty() || settings.grant.is_some();
    let target = Target::new(settings)?;
    if target.is_exposed() {
        eprintln!("warning: the credential travels without encryption");
    }
    if is_stream && text("output").is_none() {
        let print = |chunk: &[u8]| -> Result<()> {
            stdout().write_all(chunk)?;
            Ok(stdout().flush()?)
        };
        let status = target.stream(request, print).await?;
        return Ok(finish(status.as_u16(), has_credentials, embedded));
    }
    let answer = target.send(request).await?;
    let status = answer.status.as_u16();
    match text("output").filter(|_| answer.status.is_success()) {
        Some(path) => {
            fs::write(&path, &answer.bytes).with_context(|| format!("cannot write {path}"))?;
        }
        None => print(&answer)?,
    }
    Ok(finish(status, has_credentials, embedded))
}

/// An answer that is not a success is an error for the shell too.
fn finish(status: u16, has_credentials: bool, embedded: &Embedded) -> ExitCode {
    if (200..300).contains(&status) {
        return ExitCode::SUCCESS;
    }
    eprintln!("HTTP {status}");
    if matches!(status, 401 | 403) && !has_credentials {
        eprintln!("No credential was given: see {} --help", embedded.name);
    }
    ExitCode::FAILURE
}

/// JSON in lines for a person, and as it came for another program.
fn print(answer: &Answer) -> Result<()> {
    let mut out = stdout().lock();
    if out.is_terminal() && !answer.is_text() {
        let size = answer.bytes.len();
        eprintln!("{size} bytes of {}: use --output FILE", answer.content_type());
        return Ok(());
    }
    let is_json = out.is_terminal() && answer.content_type().contains("json");
    match serde_json::from_slice::<Value>(&answer.bytes).ok().filter(|_| is_json) {
        Some(value) => writeln!(out, "{value:#}")?,
        None => out.write_all(&answer.bytes)?,
    }
    let ends_well = answer.bytes.is_empty() || answer.bytes.ends_with(b"\n") || !answer.is_text();
    if !is_json && !ends_well {
        writeln!(out)?;
    }
    Ok(())
}

fn request(api: &Api, entry: &Entry, given: &ArgMatches) -> Result<Request> {
    let doc = &api.document;
    let operation = entry.operation();
    let arguments = Arguments::new(operation);
    let entry = entry.open(doc);
    let (mut values, mut fields, mut files) = (Map::new(), Map::new(), Vec::new());
    for (option, argument) in entry.each() {
        let Some(texts) = given.get_many::<String>(option) else { continue };
        let texts: Vec<&str> = texts.map(String::as_str).collect();
        let is_form = operation.body.as_ref().is_some_and(|body| body.kind == BodyKind::Multipart);
        if is_form && argument.place == Place::Body && value::is_file(doc, &argument.ty) {
            for text in texts {
                let (name, file) = (argument.wire.clone(), value::file_name(text));
                files.push(Part::File { name, file, bytes: value::bytes(text)? });
            }
            continue;
        }
        let value = value::read(doc, &argument.ty, &texts).with_context(|| option.to_owned())?;
        let Place::In(location, _) = argument.place else {
            fields.insert(argument.wire.clone(), value);
            continue;
        };
        let mut all = arguments.each(operation);
        let same = all.find(|(_, one)| one.name == argument.wire && one.location == location);
        same.and_then(|(name, _)| values.insert(name.to_owned(), value));
    }
    let slashes = given.get_flag("allow-path-slashes");
    let Some(body) = &operation.body else {
        return Request::new(operation, &arguments, &values, slashes);
    };
    let whole = given.get_one::<String>("body").map(|text| value::bytes(text)).transpose()?;
    if body.kind == BodyKind::Raw {
        // The bytes go as they are, and not as the text of some JSON.
        whole.as_ref().and_then(|_| values.insert(BODY.to_owned(), "".into()));
        let mut request = Request::new(operation, &arguments, &values, slashes)?;
        if let (Some(whole), Payload::Bytes { bytes, .. }) = (whole, &mut request.payload) {
            *bytes = whole;
        }
        return Ok(request);
    }
    let mut value = match whole {
        Some(bytes) => Some(serde_json::from_slice::<Value>(&bytes).context("--body is not JSON")?),
        None => None,
    };
    let has_fields = !fields.is_empty() || !files.is_empty() || body.required;
    if value.is_none() && entry.method.body_is_open && has_fields {
        value = Some(Map::new().into());
    }
    if let Some(Value::Object(all)) = &mut value {
        all.extend(fields);
    } else if !fields.is_empty() {
        bail!("--body is not an object, so it cannot take more fields");
    }
    value.and_then(|value| values.insert(BODY.to_owned(), value));
    let mut request = Request::new(operation, &arguments, &values, slashes)?;
    if let Payload::Parts(parts) = &mut request.payload {
        parts.extend(files);
    }
    Ok(request)
}
