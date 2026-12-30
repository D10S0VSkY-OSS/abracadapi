//! `client.rs` and `lib.rs`.

use abracadapi_plan::{NamedCredential, credentials, variable};
use abracadapi_spec::{Api, Auth, summary};

use crate::{
    docs::{code, comment, docs},
    layout, login, names,
    resource::Resource,
    text::string,
};

pub struct Client<'a> {
    pub class: String,
    pub package: String,
    pub title: String,
    /// The environment variable with the credential.
    pub variable: String,
    /// The address that the document gives, if it is a whole one.
    pub base_url: Option<&'a str>,
    api: &'a Api,
    resources: &'a [Resource],
    /// The option of each one, its variable and its place.
    credentials: Vec<(String, String, &'a Auth)>,
}

impl<'a> Client<'a> {
    pub fn new(api: &'a Api, package: &str, resources: &'a [Resource]) -> Self {
        let class = names::client(package);
        let title = summary(&api.title, 90);
        let base_url = api.base_url.as_deref();
        let mut scope = names::of_builder();
        let named = |one: NamedCredential<'a>| {
            (scope.unique(&one.name), variable(package, &one.name), one.auth)
        };
        Self {
            package: package.to_owned(),
            title: if title.is_empty() { class.clone() } else { title },
            class,
            variable: variable(package, "token"),
            base_url: base_url
                .filter(|url| url.starts_with("http://") || url.starts_with("https://")),
            api,
            resources,
            credentials: credentials(api).into_iter().map(named).collect(),
        }
    }

    /// Whether each request is signed for AWS.
    pub fn is_signed(&self) -> bool {
        self.credentials.iter().any(|(_, _, auth)| matches!(auth, Auth::Aws(_)))
    }

    pub fn write(&self) -> String {
        let class = &self.class;
        let help =
            [self.title.clone(), summary(&self.api.description, 300), self.credentials_help()];
        let oauth = if self.api.oauth.is_some() { ", from_env" } else { "" };
        let base = self.base_url.unwrap_or_default();
        let login = self.api.login.as_ref().map(|how| login::write(how, &self.package, base));
        let browser = if login.is_some() { "    browser::{BrowserLogin, Places},\n" } else { "" };
        let login = login.unwrap_or_default();
        let groups: String = self
            .resources
            .iter()
            .map(|one| format!("\n{}", one.function("resources", "'_", "&self.http")))
            .collect();
        format!(
            "//! The client.\n\nuse std::time::Duration;\n\nuse crate::{{\n    Result,\n{browser}    \
             http::{{BoxError, Http, Place, Settings{oauth}}},\n    resources,\n}};\n\n\
             {}#[derive(Clone, Debug)]\npub struct {class} {{\n    http: Http,\n}}\n\n\
             /// The options of a client. Those that are not given have a default.\n\
             pub struct {class}Builder {{\n    settings: Settings,\n}}\n\n\
             impl {class} {{\n{}{groups}{HTTP}{login}}}\n\nimpl {class}Builder {{\n{}{}}}\n",
            docs(&help, 0),
            self.write_builder(),
            self.write_options(),
            BUILD.replace("{class}", class),
        )
    }

    /// Which credential each option is.
    fn credentials_help(&self) -> String {
        let one = |(name, variable, auth): &(String, String, &Auth)| {
            let is_pair = match auth {
                Auth::Basic => ", as `user:password`",
                Auth::Aws(_) => ", as `KEY_ID:SECRET`",
                _ => "",
            };
            format!("`{name}` (`{variable}`{is_pair})")
        };
        let all: Vec<String> = self.credentials.iter().map(one).collect();
        format!(
            "Credentials, and the variables that have them when they are not given: {}.",
            all.join(", ")
        )
    }

    fn write_builder(&self) -> String {
        let class = &self.class;
        let (argument, base, note) = match self.base_url {
            Some(url) => ("", string(url), String::new()),
            None => {
                let path = self.api.base_url.as_deref().unwrap_or_default();
                let end =
                    if path.is_empty() { String::new() } else { format!(", with {}", code(path)) };
                let note =
                    format!("The document does not say where the API is: give its address{end}.");
                ("base_url: &str", "base_url".to_owned(), docs(&[note], 4))
            }
        };
        let mut out = format!("{note}    pub fn builder({argument}) -> {class}Builder {{\n");
        out.push_str(&layout::assign(8, "let mut settings", "Settings::new", &base, ";"));
        for (name, variable, auth) in &self.credentials {
            let arguments = [string(name), place(auth), string(variable)];
            out.push_str(&layout::call(8, "settings.add", &arguments, ";"));
        }
        if self.is_signed() {
            out.push_str("        settings.signer = Some(crate::aws::sign);\n");
        }
        if let Some(oauth) = &self.api.oauth {
            let mut set = |option: &str, function: &str, value: &str| {
                let target = format!("settings.{option}");
                out.push_str(&layout::assign(8, &target, function, &string(value), ";"));
            };
            set("token_url", "String::from", &oauth.token_url);
            for option in ["client_id", "client_secret"] {
                set(option, "from_env", &variable(&self.package, option));
            }
        }
        out + &format!("        {class}Builder {{ settings }}\n    }}\n")
    }

    fn write_options(&self) -> String {
        let mut out = String::new();
        for (name, variable, auth) in &self.credentials {
            let is_pair = match auth {
                Auth::Basic => " As `user:password`.",
                Auth::Aws(_) => " As `KEY_ID:SECRET`.",
                _ => "",
            };
            let about = docs(&[format!("A credential, or the variable `{variable}`.{is_pair}")], 4);
            out.push_str(&option(
                &about,
                name,
                "impl Into<String>",
                &format!("self.settings.give({}, value);", string(name)),
            ));
        }
        out.push_str(TOKEN_FROM);
        if self.api.oauth.is_some() {
            let variable = variable(&self.package, "client_id");
            out.push_str(&OAUTH.replace("{variable}", variable.trim_end_matches("_CLIENT_ID")));
        }
        out + OPTIONS
    }

    pub fn write_lib(&self, is_recursive: bool) -> String {
        let class = &self.class;
        // `cargo doc` goes down through the types, and some APIs have long circles.
        let limit = if is_recursive { "#![recursion_limit = \"256\"]\n" } else { "" };
        let aws = if self.is_signed() { "mod aws;\n" } else { "" };
        let (browser, flow, types) = match self.api.login {
            Some(_) => {
                let types = "pub use browser::{BrowserLogin, BrowserSession};\n";
                ("mod browser;\n", "mod flow;\n", types)
            }
            None => ("", "", ""),
        };
        let about = [
            format!("Rust client for {}.", self.title.trim_end_matches('.')),
            format!(
                "Start with `{class}::builder`. The operations are functions of its groups; what \
                 they take is in `params` and what they return in `models`."
            ),
        ];
        format!(
            "{}\n#![forbid(unsafe_code)]\n{limit}\n{aws}{browser}mod client;\n{flow}pub mod http;\npub mod models;\npub mod params;\n\
             pub mod resources;\n\n\
             pub use self::http::{{ApiError, Error, Events, File, Form, Page, Result, with_response}};\n\
             {types}{}\
             pub use reqwest;\n",
            comment(&about, "//!"),
            layout::export("client", class, &format!("{class}Builder"))
        )
    }
}

fn option(about: &str, name: &str, ty: &str, code: &str) -> String {
    format!(
        "{about}    pub fn {name}(mut self, value: {ty}) -> Self {{\n        {code}\n        self\n    }}\n\n"
    )
}

fn place(auth: &Auth) -> String {
    match auth {
        Auth::Bearer => "Place::Bearer".to_owned(),
        Auth::Basic => "Place::Basic".to_owned(),
        Auth::Header(name) => format!("Place::Header({})", string(name)),
        Auth::Query(name) => format!("Place::Query({})", string(name)),
        Auth::Cookie(name) => format!("Place::Cookie({})", string(name)),
        Auth::Aws(service) => format!("Place::Aws({})", string(service)),
    }
}

const HTTP: &str = "
    /// To make calls that the document does not describe.
    pub fn http(&self) -> &Http {
        &self.http
    }
";

const TOKEN_FROM: &str = "    /// A function that gives a fresh `token` before each call.
    pub fn token_from<F, T>(mut self, source: F) -> Self
    where
        F: Fn() -> T + Send + Sync + 'static,
        T: Future<Output = Result<String, BoxError>> + Send + 'static,
    {
        self.settings.give_from(source);
        self
    }

";

const OAUTH: &str =
    "    /// Who the program is, to ask for a token when there is none. Or the variable
    /// `{variable}_CLIENT_ID`.
    pub fn client_id(mut self, value: impl Into<String>) -> Self {
        self.settings.client_id = Some(value.into());
        self
    }

    /// Or the variable `{variable}_CLIENT_SECRET`.
    pub fn client_secret(mut self, value: impl Into<String>) -> Self {
        self.settings.client_secret = Some(value.into());
        self
    }

    /// What the token is for, with spaces in between.
    pub fn scopes(mut self, value: impl Into<String>) -> Self {
        self.settings.scopes = value.into();
        self
    }

    /// Where tokens are given. It may be relative to the address of the API.
    pub fn token_url(mut self, value: impl Into<String>) -> Self {
        self.settings.token_url = value.into();
        self
    }

";

const OPTIONS: &str = "    /// Another address for the API.
    pub fn base_url(mut self, value: impl Into<String>) -> Self {
        self.settings.base_url = value.into();
        self
    }

    /// The longest wait for each part of an answer: 60 seconds by default.
    pub fn timeout(mut self, value: Duration) -> Self {
        self.settings.timeout = value;
        self
    }

    /// How many times a call that is safe to repeat is tried again: 2 by default.
    pub fn max_retries(mut self, value: u32) -> Self {
        self.settings.max_retries = value;
        self
    }

    /// A header for every call.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.settings.headers.push((name.into(), value.into()));
        self
    }

    /// The header with a random key in each POST and PATCH, such as `Idempotency-Key`, for
    /// an API that has one and does not say so in its document. With it, those calls are
    /// tried again too.
    pub fn idempotency_header(mut self, name: impl Into<String>) -> Self {
        self.settings.idempotency_header = Some(name.into());
        self
    }

    /// The HTTP client to start from, with its own certificates or proxy. Redirects
    /// and timeouts are set here.
    pub fn http_client(mut self, value: reqwest::ClientBuilder) -> Self {
        self.settings.client = value;
        self
    }

";

const BUILD: &str = "    pub fn build(self) -> Result<{class}> {
        let http = Http::new(self.settings)?;
        Ok({class} { http })
    }
";
