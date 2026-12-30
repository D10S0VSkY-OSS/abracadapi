//! `client.ts` and `index.ts`.

use abracadapi_plan::{NamedCredential, camel, credentials, variable};
use abracadapi_spec::{Api, Auth, summary};

use crate::{
    layout::{Doc, fit, property, render, text},
    names,
    resource::Resource,
    text::{comment, string},
};

pub struct Client<'a> {
    pub class: String,
    /// The environment variable with the first credential.
    pub variable: String,
    pub needs_address: bool,
    /// What the variables start with.
    prefix: String,
    api: &'a Api,
    /// The name of each credential among the options.
    credentials: Vec<(String, NamedCredential<'a>)>,
}

impl<'a> Client<'a> {
    pub fn new(api: &'a Api, class: String, package: &str) -> Self {
        let package = package.rsplit('/').next().unwrap_or(package);
        let mut scope = names::of_options();
        let credentials = credentials(api).into_iter();
        Self {
            class,
            variable: variable(package, "token"),
            needs_address: address(api).is_none(),
            prefix: variable(package, "").trim_end_matches('_').to_owned(),
            api,
            credentials: credentials.map(|one| (scope.unique(&camel(&one.name)), one)).collect(),
        }
    }

    pub fn title(&self) -> String {
        let title = summary(&self.api.title, 90);
        if title.is_empty() { self.class.clone() } else { title }
    }

    pub fn write(&self, resources: &[Resource], is_checked: bool) -> String {
        let mut resources: Vec<&Resource> = resources.iter().collect();
        let fields: String = resources
            .iter()
            .map(|one| format!("\treadonly {}: {};\n", one.attribute, one.class))
            .collect();
        let starts: String = resources.iter().map(|one| start(one)).collect();
        resources.sort_by(|one, other| one.file.cmp(&other.file));
        let imports: String = resources
            .iter()
            .map(|one| {
                format!("import {{ {} }} from \"./resources/{}.js\";\n", one.class, one.file)
            })
            .collect();
        let sign = "import { sign } from \"./runtime/aws.js\";\n";
        let sign = if self.is_signed() { sign } else { "" };
        let (first, check) = match is_checked {
            true => {
                let first = "import { CHECKS } from \"./checks.js\";\n";
                (first, "import { checker } from \"./runtime/check.js\";\n")
            }
            false => ("", ""),
        };
        let about = [self.title(), summary(&self.api.description, 300)];
        let class = &self.class;
        let default = if self.needs_address { "" } else { " = {}" };
        let arguments = text(format!("options: {class}Options{default}"));
        let arguments = vec![Doc::Soft, arguments, Doc::IfBroken(",")];
        let arguments = Doc::Group(vec![Doc::Indent(arguments), Doc::Soft]);
        let constructor = render(&[text("constructor("), arguments, text(") {")], 1);
        format!(
            "/** The client. */\n\n{first}{imports}{sign}{check}import {{ Connection }} from \"./runtime/connection.js\";\n\
             import type {{ Fetch }} from \"./runtime/exchange.js\";\n\
             import type {{ Token }} from \"./runtime/settings.js\";\n\
             import type {{ Dict }} from \"./runtime/values.js\";\n\n{}{}\n\
             {}export class {class} {{\n{fields}\n{constructor}\n{}{starts}\t}}\n}}\n",
            self.constants(),
            self.options(),
            comment(&about, 0),
            self.connection(is_checked),
        )
    }

    /// Whether each request is signed for AWS.
    pub fn is_signed(&self) -> bool {
        self.credentials.iter().any(|(_, one)| matches!(one.auth, Auth::Aws(_)))
    }

    fn constants(&self) -> String {
        let one = |name: &str, value: &str| {
            let value = Doc::Indent(vec![Doc::Line, text(format!("{};", string(value)))]);
            render(&[text(format!("const {name} =")), Doc::Group(vec![value])], 0) + "\n"
        };
        let url = address(self.api).map(|url| one("BASE_URL", url));
        let token = self.api.oauth.as_ref().map(|oauth| one("TOKEN_URL", &oauth.token_url));
        let all = [url, token].into_iter().flatten().collect::<String>();
        if all.is_empty() { all } else { all + "\n" }
    }

    fn options(&self) -> String {
        let mut out = format!("export interface {}Options {{\n", self.class);
        for (at, (name, one)) in self.credentials.iter().enumerate() {
            let is_pair = match one.auth {
                Auth::Basic => ", as `user:password`",
                Auth::Aws(_) => ", as `KEY_ID:SECRET`",
                _ => "",
            };
            let (what, ty) = match at {
                0 => ("The credential, or a function that gives a fresh one", "Token"),
                _ => ("Another credential", "string"),
            };
            let variable = variable(&self.prefix, &one.name);
            let about = format!("{what}{is_pair}. By default, the variable `{variable}`.");
            out.push_str(&format!("{}\t{name}?: {ty};\n", comment(&[about], 1)));
        }
        if self.api.oauth.is_some() {
            let about = |what: &str, name: &str| {
                comment(&[format!("{what} By default, the variable `{}_{name}`.", self.prefix)], 1)
            };
            out.push_str(&format!(
                "{}\tclientId?: string;\n{}\tclientSecret?: string;\n\
                 \t/** Separated by spaces. */\n\tscopes?: string;\n\
                 \t/** Where the identifier and the secret are changed for a token. */\n\
                 \ttokenUrl?: string;\n",
                about("Changed for a token, with its secret, when there is no token.", "CLIENT_ID"),
                about("The secret of `clientId`.", "CLIENT_SECRET"),
            ));
        }
        let (about, mark) = match (&self.api.base_url, self.needs_address) {
            (Some(url), true) => {
                (format!("The address of the API. The document only gives {url:?}."), "")
            }
            (None, true) => {
                ("The address of the API. The document does not give it.".to_owned(), "")
            }
            _ => ("The address of the API.".to_owned(), "?"),
        };
        out.push_str(&format!(
            "{}\tbaseUrl{mark}: string;\n\
             \t/** Milliseconds to wait for an answer: 60 000 by default. */\n\ttimeout?: number;\n\
             \t/** How many times a safe call is tried again: 2 by default. */\n\
             \tmaxRetries?: number;\n\
             \t/** More headers for every call. */\n\theaders?: Dict<string>;\n\
             \t/** The header with a random key in each POST and PATCH, such as `Idempotency-Key`,\n\
             \t * for an API that has one and does not say so in its document. With it, those\n\
             \t * calls are tried again too. */\n\
             \tidempotencyHeader?: string;\n\
             \t/** Another `fetch`, for a proxy, a private certificate or a test. */\n\
             \tfetch?: Fetch;\n}}\n",
            comment(&[about], 1)
        ));
        out
    }

    fn connection(&self, is_checked: bool) -> String {
        let credentials: String = self
            .credentials
            .iter()
            .map(|(name, one)| {
                let (place, wire) = place(one.auth);
                format!(
                    "\t\t\t\t{{\n\t\t\t\t\tplace: \"{place}\",\n\t\t\t\t\tname: {},\n\
                 {}{}\t\t\t\t}},\n",
                    string(wire),
                    property("variable", string(&variable(&self.prefix, &one.name)), 5),
                    property("secret", format!("options.{name}"), 5),
                )
            })
            .collect();
        let oauth = match self.api.oauth {
            Some(_) => format!(
                "\t\t\toauth: {{\n\t\t\t\ttokenUrl: options.tokenUrl ?? TOKEN_URL,\n\
                 \t\t\t\tscopes: options.scopes,\n\t\t\t\tclientId: options.clientId,\n\
                 \t\t\t\tclientSecret: options.clientSecret,\n{}\t\t\t}},\n",
                property("prefix", string(&self.prefix), 4)
            ),
            None => String::new(),
        };
        let sign = if self.is_signed() { "\t\t\tsign,\n" } else { "" };
        let check = if is_checked { "\t\t\tcheck: checker(CHECKS),\n" } else { "" };
        let default = if self.needs_address { "" } else { " ?? BASE_URL" };
        format!(
            "\t\tconst client = new Connection({{\n\t\t\tbaseUrl: options.baseUrl{default},\n\
             \t\t\tcredentials: [\n{credentials}\t\t\t],\n{oauth}{sign}{check}\
             \t\t\ttimeout: options.timeout,\n\t\t\tmaxRetries: options.maxRetries,\n\
             \t\t\theaders: options.headers,\n\t\t\tidempotencyHeader: options.idempotencyHeader,\n\t\t\tfetch: options.fetch,\n\t\t}});\n"
        )
    }

    pub fn index(&self, resources: &[Resource], has_inputs: bool, has_models: bool) -> String {
        let class = &self.class;
        let mut files: Vec<&str> = resources.iter().map(|one| one.file.as_str()).collect();
        files.sort_unstable();
        let files: String = files
            .iter()
            .map(|file| format!("export type * from \"./resources/{file}.js\";\n"))
            .collect();
        let names = vec![
            Doc::Line,
            text(format!("{class},")),
            Doc::Line,
            text(format!("type {class}Options")),
            Doc::IfBroken(","),
        ];
        let names = Doc::Group(vec![text("{"), Doc::Indent(names), Doc::Line, text("}")]);
        let own = render(&[text("export "), names, text(" from \"./client.js\";")], 0);
        let inputs = "export type * as inputs from \"./inputs.js\";\n";
        let models = "export type * from \"./models.js\";\n";
        format!(
            "{}\n{own}\n{}{}{files}\
             export * from \"./runtime/errors.js\";\n\
             export type {{ Fetch }} from \"./runtime/exchange.js\";\n\
             export {{ Page }} from \"./runtime/pages.js\";\n\
             export type {{ CallOptions, Token }} from \"./runtime/settings.js\";\n\
             export type {{ Dict, Upload }} from \"./runtime/values.js\";\n",
            comment(&[self.title()], 0),
            if has_inputs { inputs } else { "" },
            if has_models { models } else { "" },
        )
    }
}

/// The address of the document when it is complete.
fn address(api: &Api) -> Option<&str> {
    let url = api.base_url.as_deref()?;
    let is_complete = ["https://", "http://"].iter().any(|start| url.starts_with(start));
    is_complete.then_some(url)
}

fn start(one: &Resource) -> String {
    let field = format!("this.{} =", one.attribute);
    let new = format!("new {}(", one.class);
    let argument = Doc::Indent(vec![Doc::Soft, text("client"), Doc::IfBroken(",")]);
    let end = [Doc::Group(vec![argument, Doc::Soft]), text(");")];
    let together = [vec![text(format!("{field} {new}"))], end.to_vec()].concat();
    // The class goes to the next line only when even its name does not fit.
    if fit(&together, 2) || fit(together.get(..1).unwrap_or_default(), 2) {
        return render(&together, 2) + "\n";
    }
    let start = render(&[text(field)], 2);
    format!("{start}\n{}\n", render(&[vec![text(new)], end.to_vec()].concat(), 3))
}

/// Where a credential goes and the name that it has there.
fn place(auth: &Auth) -> (&'static str, &str) {
    match auth {
        Auth::Bearer => ("bearer", ""),
        Auth::Basic => ("basic", ""),
        Auth::Header(name) => ("header", name),
        Auth::Query(name) => ("query", name),
        Auth::Cookie(name) => ("cookie", name),
        Auth::Aws(service) => ("aws", service),
    }
}
