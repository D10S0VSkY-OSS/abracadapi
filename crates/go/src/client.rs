//! `client.go`: the client, and the options that depend on the API.

use abracadapi_plan::{NamedCredential, credentials, snake, variable};
use abracadapi_spec::{Api, Auth, summary};

use crate::{
    names::{Scope, exported},
    service::Service,
    text::{Table, comment, string},
    types::Types,
};

/// What gives the name to the variables: `PET_STORE_TOKEN`.
pub struct Client<'a> {
    pub api: &'a Api,
    pub word: &'a str,
    pub package: &'a str,
    pub services: &'a [Service],
}

impl Client<'_> {
    pub fn title(&self) -> String {
        let title = summary(&self.api.title, 90);
        if title.is_empty() { exported(self.word) } else { title }
    }

    pub fn write(&self, types: &mut Types) -> String {
        let about = [
            format!("Package {} is a client of {}.", self.package, self.title()),
            summary(&self.api.description, 300),
        ];
        let mut table = Table::default();
        for service in self.services {
            table.row("", vec![service.field.clone(), format!("*{}", service.name)]);
        }
        let services: String = self.services.iter().map(|one| one.start("client")).collect();
        format!(
            "{}package {}\n\nimport (\n\t\"os\"\n\t\"time\"\n)\n\n\
             // Client has the operations of the API, by group.\ntype Client struct {{\n{}}}\n\n\
             {}func New(options ...Option) (*Client, error) {{\n{}\
             \tfor _, option := range options {{\n\t\toption(&s)\n\t}}\n\
             \tapi, err := connect(s)\n\tif err != nil {{\n\t\treturn nil, err\n\t}}\n\
             \tclient := &Client{{}}\n{services}\treturn client, nil\n}}\n{}{}",
            comment(&about, ""),
            self.package,
            table.finish(),
            comment(&[self.credentials_help()], ""),
            self.settings(),
            self.options(types),
            self.login()
        )
    }

    /// The settings before the options.
    fn settings(&self) -> String {
        let mut out = "\ts := settings{timeout: 60 * time.Second, retries: 2}\n".to_owned();
        if let Some(url) = &self.api.base_url {
            out.push_str(&format!("\ts.base = {}\n", string(url)));
        }
        out.push_str("\ts.credentials = []credential{\n");
        for one in credentials(self.api) {
            let (place, name) = place(one.auth);
            let variable = variable(self.word, &one.name);
            out.push_str(&format!(
                "\t\t{{{place}, {}, os.Getenv(\"{variable}\")}},\n",
                string(name)
            ));
        }
        out.push_str("\t}\n");
        if credentials(self.api).iter().any(|one| matches!(one.auth, Auth::Aws(_))) {
            out.push_str("\ts.signer = signAWS\n");
        }
        if let Some(oauth) = &self.api.oauth {
            let [id, secret] = self.grant_variables();
            out.push_str(&format!(
                "\ts.tokens = &grant{{\n\t\tid:      os.Getenv(\"{id}\"),\n\t\t\
                 secret:  os.Getenv(\"{secret}\"),\n\t\taddress: {},\n\t}}\n",
                string(&oauth.token_url)
            ));
        }
        out
    }

    /// What the login of a person with a browser has to know.
    fn login(&self) -> String {
        let Some(how) = &self.api.login else { return String::new() };
        let [authorization, token, discovery] = how.places().map(string);
        let [id, secret] = self.grant_variables().map(|name| string(&name));
        let base = string(self.api.base_url.as_deref().unwrap_or_default());
        format!(
            "\nvar knownPlaces = browserPlaces{{\n\tbase:          {base},\n\
             \tauthorization: {authorization},\n\ttoken:         {token},\n\
             \tdiscovery:     {discovery},\n\tid:            {id},\n\tsecret:        {secret},\n}}\n"
        )
    }

    pub fn grant_variables(&self) -> [String; 2] {
        ["client_id", "client_secret"].map(|option| variable(self.word, option))
    }

    /// One option per credential.
    fn options(&self, types: &mut Types) -> String {
        let mut out = String::new();
        for (at, one) in credentials(self.api).iter().enumerate() {
            let words = snake(&one.name);
            let option = match at {
                0 => "WithToken".to_owned(),
                _ => types.scope.unique(&format!("With{}", exported(&words))),
            };
            let argument = Scope::default().argument(&words);
            let what = match one.auth {
                Auth::Basic => "the user and password, as user:password",
                Auth::Aws(_) => "the credential of AWS, as KEY_ID:SECRET",
                Auth::Bearer => "the token",
                _ => "the key",
            };
            let variable = variable(self.word, &one.name);
            let about =
                format!("{option} gives {what}. Without it, the variable {variable} is used.");
            out.push_str(&format!(
                "\n{}func {option}({argument} string) Option {{\n\treturn withSecret({at}, {argument})\n}}\n",
                comment(&[about], "")
            ));
        }
        out
    }

    fn credentials_help(&self) -> String {
        let one = |one: &NamedCredential| variable(self.word, &one.name);
        let mut all: Vec<String> = credentials(self.api).iter().map(one).collect();
        all.extend(self.api.oauth.iter().flat_map(|_| self.grant_variables()));
        format!(
            "New gives a client with these options. Credentials that are not given come from the \
             environment: {}.",
            all.join(", ")
        )
    }
}

/// Where a credential goes and the name that it has there.
fn place(auth: &Auth) -> (&'static str, &str) {
    match auth {
        Auth::Bearer => ("bearer", ""),
        Auth::Basic => ("basic", ""),
        Auth::Header(name) => ("inHeader", name),
        Auth::Query(name) => ("inQuery", name),
        Auth::Cookie(name) => ("inCookie", name),
        Auth::Aws(service) => ("inSignature", service),
    }
}
