//! What the person can write: groups, commands and options.

use std::collections::HashSet;

use abracadapi_plan::{Argument, Method, Named, Place, groups, variable};
use abracadapi_spec::{Api, Auth, BodyKind, Document, Location, Operation, outline, summary};
use clap::{Arg, ArgAction, Args, Command};

use crate::{login::Options, value};

/// Options that every command has. An argument of the API with one of these names
/// gets `api-` in front.
const OPTIONS: [&str; 10] = [
    "help",
    "version",
    "body",
    "output",
    "base-url",
    "timeout",
    "ca-cert",
    "allow-path-slashes",
    "scopes",
    "header",
];

/// The commands of an API with a login.
pub const LOGIN: [&str; 2] = ["login", "logout"];

/// One command, whose options are read only when they are needed.
pub struct Entry<'a> {
    pub group: String,
    pub name: String,
    named: Named<'a>,
}

/// The option of each argument.
pub struct Opened<'a> {
    pub method: Method<'a>,
    options: Vec<String>,
}

impl<'a> Entry<'a> {
    pub fn operation(&self) -> &'a Operation {
        self.named.operation
    }

    pub fn open(&self, doc: &Document) -> Opened<'a> {
        let method = Method::new(doc, self.named.clone());
        let mut used = HashSet::new();
        let option = |argument: &Argument| {
            let name = kebab(&argument.name);
            let is_ours = OPTIONS.contains(&name.as_str());
            unique(if is_ours { format!("api-{name}") } else { name }, &mut used)
        };
        // A whole body is always `--body`.
        let is_field = |one: &&Argument| one.place != Place::Body || method.body_is_open;
        let options = method.arguments.iter().filter(is_field).map(option).collect();
        Opened { method, options }
    }
}

impl Opened<'_> {
    pub fn each(&self) -> impl Iterator<Item = (&str, &Argument)> {
        let is_field = |one: &&Argument| one.place != Place::Body || self.method.body_is_open;
        let arguments = self.method.arguments.iter().filter(is_field);
        self.options.iter().map(String::as_str).zip(arguments)
    }
}

/// `per_page` gives `per-page`.
fn kebab(name: &str) -> String {
    name.replace('_', "-")
}

fn unique(name: String, used: &mut HashSet<String>) -> String {
    let mut free = name.clone();
    let mut count = 2;
    while !used.insert(free.clone()) {
        free = format!("{name}-{count}");
        count += 1;
    }
    free
}

pub fn entries(api: &Api) -> Vec<Entry<'_>> {
    let mut entries = Vec::new();
    let own = ["help", "completion"].into_iter().chain(api.login.iter().flat_map(|_| LOGIN));
    let mut names = own.map(str::to_owned).collect();
    for group in groups(&api.operations) {
        let own = unique(kebab(&group.name), &mut names);
        let mut methods = HashSet::from(["help".to_owned()]);
        for named in group.methods {
            let name = unique(kebab(&named.name), &mut methods);
            entries.push(Entry { group: own.clone(), name, named });
        }
    }
    entries
}

/// Only the command that the person asks for has its options read: an API may have
/// thousands of them. Without one, all are read, as completion needs them.
pub fn build(api: &Api, name: &str, entries: &[Entry], asked: Option<(&str, &str)>) -> Command {
    let title = if api.title.is_empty() { name } else { &api.title };
    let mut root = Command::new(name.to_owned())
        .about(format!("{} ({})", summary(title, 90), api.version))
        .after_help(credentials_help(api, name))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .args(common(api));
    let mut start = 0;
    while let Some(first) = entries.get(start) {
        let same = |entry: &&Entry| entry.group == first.group;
        let all: Vec<&Entry> = entries.iter().skip(start).take_while(same).collect();
        start += all.len();
        let one = |entry: &&Entry| {
            let is_asked = asked.is_none_or(|asked| asked == (&entry.group, &entry.name));
            command(api, entry, is_asked)
        };
        let group = Command::new(first.group.clone())
            .about(format!("{} commands", all.len()))
            .subcommand_required(true)
            .arg_required_else_help(true)
            .subcommands(all.iter().map(one));
        root = root.subcommand(group);
    }
    let shell =
        Arg::new("shell").required(true).value_parser(clap::value_parser!(clap_complete::Shell));
    if api.login.is_some() {
        let login = Command::new("login").about("Get a token with your browser");
        root = root
            .subcommand(Options::augment_args(login))
            .subcommand(Command::new("logout").about("Forget the token of the login"));
    }
    root.subcommand(Command::new("completion").about("Write the completion of a shell").arg(shell))
}

fn common(api: &Api) -> Vec<Arg> {
    let option = |name: &'static str, value: &'static str, help: &'static str| {
        Arg::new(name).long(name).value_name(value).help(help).global(true)
    };
    let mut all = vec![
        option("base-url", "URL", "The address of the API").default_values(api.base_url.clone()),
        option("timeout", "SECONDS", "How long to wait for the answer")
            .default_value("60")
            .value_parser(clap::value_parser!(u64)),
        option("ca-cert", "FILE", "Certificates in PEM to trust besides those of the system"),
        option("header", "HEADER", "A header to send, as in 'X-Tenant: a' (repeat it for more)")
            .action(ArgAction::Append),
        option("output", "FILE", "Write the answer in a file").short('o'),
        option("allow-path-slashes", "", "Let a path value contain slashes, as in src/main.rs")
            .action(ArgAction::SetTrue),
    ];
    if api.oauth.is_some() {
        all.push(option(
            "scopes",
            "SCOPES",
            "What to ask for when changing a client id for a token",
        ));
    }
    all
}

fn credentials_help(api: &Api, name: &str) -> String {
    let mut text = "Credentials, in variables of the environment:".to_owned();
    for one in abracadapi_plan::credentials(api) {
        let what = match one.auth {
            Auth::Basic => "  user:password",
            Auth::Aws(_) => "  KEY_ID:SECRET, or the variables of AWS",
            _ => "",
        };
        text.push_str(&format!("\n  {}{what}", variable(name, &one.name)));
    }
    if api.oauth.is_some() {
        let [id, secret] = ["client_id", "client_secret"].map(|option| variable(name, option));
        text.push_str(&format!("\n  {id} and {secret}, to ask for a token"));
    }
    if api.login.is_some() {
        text.push_str(&format!("\nOr a login with your browser: {name} login"));
    }
    text
}

fn command(api: &Api, entry: &Entry, is_asked: bool) -> Command {
    let operation = entry.operation();
    let about = Some(summary(&operation.summary, 100)).filter(|about| !about.is_empty());
    let about = about.unwrap_or_else(|| format!("{} {}", operation.method, operation.path));
    let command = Command::new(entry.name.clone()).about(about);
    if !is_asked {
        return command;
    }
    let returns = outline::of_reply(&api.document, operation, 1);
    let mut command =
        command.after_help(format!("{} {}\nReturns {returns}", operation.method, operation.path));
    let entry = entry.open(&api.document);
    for (name, argument) in entry.each() {
        command = command.arg(option(api, name, argument, entry.method.body_is_open));
    }
    let Some(body) = &operation.body else { return command };
    let help = match body.kind {
        BodyKind::Raw => "What to send: text, @file or - (standard input)",
        _ => "The whole body in JSON: text, @file or - (standard input)",
    };
    let is_required = body.required && !entry.method.body_is_open;
    command.arg(Arg::new("body").long("body").value_name("BODY").help(help).required(is_required))
}

fn option(api: &Api, name: &str, argument: &Argument, body_is_open: bool) -> Arg {
    let doc = &api.document;
    let is_file = argument.place == Place::Body && value::is_file(doc, &argument.ty);
    let shown = if is_file { "@file".to_owned() } else { outline::of_type(doc, &argument.ty, 1) };
    let help = format!("{} [{}]", argument.about, summary(&shown, 200));
    let arg = Arg::new(name.to_owned())
        .help(help.trim().to_owned())
        .value_name(name.to_uppercase())
        .allow_hyphen_values(true);
    if argument.is_in_path() {
        return arg.required(true);
    }
    let is_list = value::is_list(doc, &argument.ty);
    let arg = arg.long(name.to_owned());
    let arg = arg.action(if is_list { ArgAction::Append } else { ArgAction::Set });
    match argument.place {
        Place::Body if body_is_open && argument.required => arg.required_unless_present("body"),
        Place::In(Location::Path, _) | Place::Body => arg,
        Place::In(..) => arg.required(argument.required),
    }
}
