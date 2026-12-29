//! `client.py` and `__init__.py`.

use abracadapi_plan::{NamedCredential, Scope, credentials, pascal, variable};
use abracadapi_spec::{Api, Auth, summary};

use crate::{
    imports::import,
    resource::Resource,
    text::{docstring, string},
};

pub struct Client<'a> {
    pub class: String,
    pub package: String,
    /// The environment variable with the credential.
    pub variable: String,
    api: &'a Api,
    resources: &'a [Resource],
}

const ERRORS: [&str; 11] = [
    "ApiError",
    "BadRequest",
    "Conflict",
    "ConnectionFailed",
    "NotAllowed",
    "NotAuthenticated",
    "NotFound",
    "ServerError",
    "StatusError",
    "TooManyRequests",
    "UnexpectedReply",
];
/// The other names in the files of the client.
const OTHERS: [&str; 7] =
    ["Page", "AsyncPage", "SyncBase", "AsyncBase", "Credential", "Mapping", "OMIT"];

impl<'a> Client<'a> {
    pub fn new(api: &'a Api, package: &str, resources: &'a [Resource]) -> Self {
        Self {
            class: Scope::new(&[&ERRORS, &OTHERS]).unique(&pascal(package)),
            package: package.to_owned(),
            variable: variable(package, "token"),
            api,
            resources,
        }
    }

    /// Whether each request is signed for AWS.
    pub fn is_signed(&self) -> bool {
        self.api.credentials.iter().any(|one| matches!(one.auth, Auth::Aws(_)))
    }

    pub fn write(&self) -> String {
        let one = |r: &Resource| {
            let mut names = [format!("Async{}", r.class), r.class.clone()];
            names.sort_by_key(|name| name.to_lowercase());
            import(4, &format!(".resources.{}", r.attribute), &names)
        };
        let mut types: Vec<String> = self.resources.iter().map(one).collect();
        types.sort();
        let types = types.concat();
        let base = match &self.api.base_url {
            Some(url) => format!("base_url: str = {}", string(url)),
            None => "base_url: str".to_owned(),
        };
        let places: String = credentials(self.api)
            .iter()
            .map(|one| {
                let (place, name) = place(one.auth);
                let variable = variable(&self.package, &one.name);
                format!("    (\"{place}\", {}, \"{variable}\"),\n", string(name))
            })
            .collect();
        let (os, grant) = match self.api.oauth {
            Some(_) => ("import os\n", "from ._oauth import grant\n"),
            None => ("", ""),
        };
        let sign = if self.is_signed() { "from ._aws import sign\n" } else { "" };
        let head = format!(
            "\"\"\"The clients.\"\"\"\n\nfrom __future__ import annotations\n\n{os}\
             from collections.abc import {{names}}\nfrom functools import cached_property\n\
             from typing import TYPE_CHECKING\n\nimport httpx\n\nfrom ._async import AsyncBase\n{sign}\
             from ._base import Place\n{grant}from ._sync import SyncBase\n\n\
             if TYPE_CHECKING:\n{}\n_PLACES: list[tuple[Place, str, str]] = [\n{places}]\n",
            if types.is_empty() { "    pass\n" } else { &types },
        );
        let head = head.replace("{names}", "Awaitable, Callable, Mapping");
        let sync = self.write_class("", "SyncBase", "httpx.Client", &base);
        let asynchronous = self.write_class("Async", "AsyncBase", "httpx.AsyncClient", &base);
        format!("{head}{sync}{asynchronous}")
    }

    fn write_class(&self, prefix: &str, parent: &str, http: &str, base: &str) -> String {
        let about = summary(&self.api.description, 300);
        let title = if self.api.title.is_empty() {
            self.class.clone()
        } else {
            summary(&self.api.title, 90)
        };
        let parts = [title, about, self.credentials_help()];
        let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        let credentials = credentials(self.api);
        let others = credentials.iter().skip(1);
        let options: String = others
            .clone()
            .map(|one| format!("        {}: str | None = None,\n", one.name))
            .collect();
        let names: String = others.map(|one| format!(", {}", one.name)).collect();
        let token = if prefix.is_empty() { "str" } else { "str | Awaitable[str]" };
        let (oauth, grant) = match &self.api.oauth {
            Some(oauth) => (
                format!(
                    "        client_id: str | None = None,\n        client_secret: str | None = None,\n        \
                     scopes: str = \"\",\n        token_url: str = {},\n",
                    string(&oauth.token_url)
                ),
                format!(
                    "None\n        if not (token or os.environ.get(_PLACES[0][2])):\n            oauth = grant(\n                \
                     \"{}\", base_url, token_url, client_id, client_secret, scopes\n            )",
                    variable(&self.package, "").trim_end_matches('_')
                ),
            ),
            None => (String::new(), "None".to_owned()),
        };
        let signer = if self.is_signed() { "\n    _signer = staticmethod(sign)\n" } else { "" };
        let mut out =
            format!("\n\nclass {prefix}{}({parent}):\n{}", self.class, docstring(&parts, 4));
        out.push_str(&format!(
            "{signer}\n    def __init__(\n        self,\n        *,\n        \
             token: str | Callable[[], {token}] | None = None,\n{options}{oauth}        {base},\n        \
             timeout: float = 60.0,\n        max_retries: int = 2,\n        headers: Mapping[str, str] | None = None,\n        \
             idempotency_header: str | None = None,\n        \
             http_client: {http} | None = None,\n    ) -> None:\n        \
             oauth = {grant}\n        \
             secrets = [token if isinstance(token, str) else None{names}]\n        \
             super().__init__(base_url, _PLACES, secrets, oauth, max_retries, headers, idempotency_header)\n        \
             self._start(http_client or {http}(timeout=timeout), token)\n",
        ));
        for resource in self.resources {
            let class = format!("{prefix}{}", resource.class);
            out.push_str(&format!(
                "\n    @cached_property\n    def {0}(self) -> {class}:\n{1}\n        return {class}(self)\n",
                resource.attribute,
                import(8, &format!(".resources.{}", resource.attribute), std::slice::from_ref(&class))
            ));
        }
        out
    }

    /// Which credential each option is.
    fn credentials_help(&self) -> String {
        let one = |one: &NamedCredential| {
            let is_pair = match one.auth {
                Auth::Basic => ", as ``user:password``",
                Auth::Aws(_) => ", as ``KEY_ID:SECRET``",
                _ => "",
            };
            format!("``{}`` ({}{is_pair})", one.name, variable(&self.package, &one.name))
        };
        let all: Vec<String> = credentials(self.api).iter().map(one).collect();
        let oauth = match self.api.oauth {
            Some(_) => {
                let [id, secret] =
                    ["client_id", "client_secret"].map(|option| variable(&self.package, option));
                format!(
                    " ``client_id`` ({id}) and ``client_secret`` ({secret}) are changed for a token."
                )
            }
            None => String::new(),
        };
        format!("Credentials, or the variables that have them: {}.{oauth}", all.join(", "))
    }

    pub fn write_init(&self) -> String {
        let class = &self.class;
        let mut all = vec![
            "OMIT".to_owned(),
            class.clone(),
            format!("Async{class}"),
            "AsyncPage".into(),
            "Page".into(),
        ];
        all.extend(ERRORS.map(str::to_owned));
        // Constants go before classes, as ruff sorts them.
        let is_constant = |name: &str| name.len() > 1 && !name.contains(|c: char| c.is_lowercase());
        all.sort_by_key(|name| (!is_constant(name), name.clone()));
        let mut clients = [format!("Async{class}"), class.clone()];
        clients.sort_by_key(|name| (!is_constant(name), name.to_lowercase()));
        let clients = import(0, ".client", &clients);
        all.push("record_responses".to_owned());
        let quoted: String = all.iter().map(|name| format!("    \"{name}\",\n")).collect();
        let names: String = ERRORS.iter().map(|name| format!("    {name},\n")).collect();
        let title = summary(&self.api.title, 90);
        format!(
            "{}\nfrom ._errors import (\n{names})\nfrom ._pages import AsyncPage, Page\nfrom ._responses import record_responses\nfrom ._values import OMIT\n\
             {clients}\n__all__ = [\n{quoted}]\n",
            docstring(&[if title.is_empty() { class.clone() } else { title }], 0)
        )
    }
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
