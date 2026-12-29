//! Gives an API to a coding agent, with the files that a team shares in its repository.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use abracadapi_plan::{credentials, title, variable};
use abracadapi_spec::Api;
use anyhow::{Context, Result, bail};
use clap::ValueEnum;
use serde_json::{Value, json};

use crate::{outcome::Outcome, recipe::clean, source};

const SKILL: &str = include_str!("../skills/abracadapi/SKILL.md");
/// The same version tomorrow, on every machine of the team.
const PACKAGE: &str = concat!("abracadapi@", env!("CARGO_PKG_VERSION"));

#[derive(clap::Args)]
pub struct Args {
    /// The OpenAPI document, in JSON or YAML: a file inside this folder or an address. Without it,
    /// the agent learns to use abracadapi
    document: Option<PathBuf>,
    #[arg(long, value_enum)]
    to: Agent,
    /// The name of the tools and of the variables with the credentials [default: from the title]
    #[arg(long)]
    name: Option<String>,
    /// The address of the API, when it is not the one in the document
    #[arg(long)]
    base_url: Option<String>,
    /// Offer also the operations that create, change or delete
    #[arg(long)]
    allow_write: bool,
    /// Offer only the operations with this tag (repeat it for more)
    #[arg(long, value_name = "TAG")]
    only: Vec<String>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Agent {
    Claude,
    Codex,
}

/// A server as the agent starts it.
struct Server {
    name: String,
    arguments: Vec<String>,
    /// With the credentials.
    variables: Vec<String>,
}

pub fn run(args: &Args) -> Result<Outcome> {
    let Some(document) = &args.document else { return teach(args.to) };
    let document = source::local(document)?;
    let mut api = source::read(&document)?;
    if api.base_url.is_none() && args.base_url.is_none() {
        bail!("the document has no server address: pass --base-url");
    }
    let hidden = api.narrow(&args.only, args.allow_write)?;
    let server = server(args, &api, inside(&document)?)?;
    let path = match args.to {
        Agent::Claude => in_json(Path::new(".mcp.json"), &server)?,
        Agent::Codex => in_toml(Path::new(".codex/config.toml"), &server)?,
    };
    let count = api.operations.len();
    let mut text = format!("{}: {} has {count} operations", path.display(), server.name);
    if hidden > 0 {
        text.push_str(&format!(
            "\n{hidden} operations that write were left out (--allow-write adds them)"
        ));
    }
    if !server.variables.is_empty() {
        text.push_str(&format!("\nThe credentials go in {}", server.variables.join(", ")));
    }
    if api.login.is_some() {
        let document = document.display();
        text.push_str(&format!(
            "\nTo log in with a browser: uvx {PACKAGE} login {document} --name={}{}",
            server.name,
            args.base_url.iter().map(|url| format!(" --base-url={url}")).collect::<String>()
        ));
    }
    text.push_str("\nStart the agent again in this folder to have it");
    let data = json!({ "name": server.name, "operations": count, "variables": server.variables });
    Ok(Outcome::written(&path, text, data))
}

/// The skill of this program.
fn teach(agent: Agent) -> Result<Outcome> {
    let path = Path::new(match agent {
        Agent::Claude => ".claude/skills/abracadapi/SKILL.md",
        Agent::Codex => ".agents/skills/abracadapi/SKILL.md",
    });
    save(path, SKILL)?;
    let text = format!("{}: the agent now knows abracadapi", path.display());
    Ok(Outcome::written(path, text, json!({})))
}

fn server(args: &Args, api: &Api, document: String) -> Result<Server> {
    let name = args.name.as_deref().unwrap_or_else(|| title(&api.title, None));
    let name = abracadapi_skill::slug(name);
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        bail!("{name:?} is not a name for tools: choose one with --name");
    }
    let mut arguments = vec![PACKAGE.to_owned(), "mcp".to_owned(), document];
    arguments.push(format!("--name={name}"));
    arguments.extend(args.base_url.iter().map(|url| format!("--base-url={url}")));
    arguments.extend(args.only.iter().map(|tag| format!("--only={tag}")));
    arguments.extend(args.allow_write.then(|| "--allow-write".to_owned()));
    let mut options: Vec<String> = credentials(api).into_iter().map(|one| one.name).collect();
    if api.oauth.is_some() || api.login.is_some() {
        options.extend(["client_id", "client_secret"].map(str::to_owned));
    }
    let variables = options.iter().map(|option| variable(&name, option)).collect();
    Ok(Server { name, arguments, variables })
}

/// The document relative to this folder: the files are shared, and those of others have
/// different paths.
fn inside(document: &Path) -> Result<String> {
    let here = clean(&env::current_dir()?).context("this folder has no path")?;
    let document = clean(document).context("the document has no path")?;
    let Ok(document) = document.strip_prefix(&here) else {
        bail!("run it in the folder of the project, with the document inside");
    };
    Ok(document.to_string_lossy().replace('\\', "/"))
}

fn in_json(path: &Path, server: &Server) -> Result<PathBuf> {
    let old = existing(path)?.unwrap_or_else(|| "{}".to_owned());
    let mut all: Value = serde_json::from_str(&old)
        .with_context(|| format!("{} is not valid JSON", path.display()))?;
    // Empty when the person does not have it, instead of an error for the whole file.
    let env: serde_json::Map<String, Value> = server
        .variables
        .iter()
        .map(|name| (name.clone(), format!("${{{name}:-}}").into()))
        .collect();
    let entry = json!({ "command": "uvx", "args": server.arguments, "env": env });
    let servers = all.as_object_mut().map(|all| all.entry("mcpServers").or_insert(json!({})));
    let servers = servers.and_then(Value::as_object_mut);
    let servers = servers.with_context(|| format!("{} is not as expected", path.display()))?;
    if servers.get(&server.name).is_some_and(|old| !old.to_string().contains("\"abracadapi@")) {
        bail!("{} already has another {}: choose --name", path.display(), server.name);
    }
    servers.insert(server.name.clone(), entry);
    save(path, &format!("{all:#}\n"))?;
    Ok(path.to_owned())
}

/// Adds a table at the end, which leaves the comments of the person as they are.
fn in_toml(path: &Path, server: &Server) -> Result<PathBuf> {
    let old = existing(path)?.unwrap_or_default();
    let head = format!("[mcp_servers.{}]", server.name);
    // JSON writes texts and lists of texts as TOML does.
    let new = format!(
        "{head}\ncommand = \"uvx\"\nargs = {}\nenv_vars = {}\n",
        json!(server.arguments),
        json!(server.variables)
    );
    if old.contains(&new) {
        return Ok(path.to_owned());
    }
    // shortcut: the file is not parsed, so a server that is already there is changed by hand;
    // use a TOML editor if people ask for more.
    let is_strange = old.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("mcp_servers")
            || line.starts_with(&head)
            || line.starts_with(&format!("[mcp_servers.\"{}\"]", server.name))
    });
    if is_strange {
        bail!("{} already has {}: take it out, or choose --name", path.display(), server.name);
    }
    let gap = if old.is_empty() || old.ends_with("\n\n") {
        ""
    } else if old.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    save(path, &format!("{old}{gap}{new}"))?;
    Ok(path.to_owned())
}

fn existing(path: &Path) -> Result<Option<String>> {
    let read =
        || fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()));
    path.exists().then(read).transpose()
}

fn save(path: &Path, text: &str) -> Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}
