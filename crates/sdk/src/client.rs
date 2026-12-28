//! `client.py` and `__init__.py`.

use api2sdk_spec::{Api, Auth, summary};

use crate::{
    imports::import,
    names::{Scope, pascal},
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
            class: Scope::with(&[&ERRORS[..], &OTHERS[..]].concat()).unique(&pascal(package)),
            package: package.to_owned(),
            variable: format!("{}_TOKEN", package.to_uppercase()),
            api,
            resources,
        }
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
        let (place, name) = match &self.api.auth {
            Auth::Bearer => ("bearer", ""),
            Auth::Basic => ("basic", ""),
            Auth::Header(name) => ("header", name.as_str()),
            Auth::Query(name) => ("query", name.as_str()),
            Auth::Cookie(name) => ("cookie", name.as_str()),
        };
        let head = format!(
            "\"\"\"The clients.\"\"\"\n\nfrom __future__ import annotations\n\nimport os\nfrom collections.abc import Mapping\n\
             from functools import cached_property\nfrom typing import TYPE_CHECKING\n\nimport httpx\n\n\
             from ._async import AsyncBase\nfrom ._base import Credential\nfrom ._sync import SyncBase\n\n\
             if TYPE_CHECKING:\n{}\n_CREDENTIAL: Credential = (\"{place}\", {})\n",
            if types.is_empty() { "    pass\n" } else { &types },
            string(name)
        );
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
        let credential = match self.api.auth {
            Auth::Basic => "``token`` is ``user:password``",
            _ => "``token`` is the credential",
        };
        let token = format!("{credential}. Without it, the client reads {}.", self.variable);
        let parts: Vec<String> =
            [title, about, token].into_iter().filter(|part| !part.is_empty()).collect();
        let mut out =
            format!("\n\nclass {prefix}{}({parent}):\n{}", self.class, docstring(&parts, 4));
        out.push_str(&format!(
            "\n    def __init__(\n        self,\n        *,\n        token: str | None = None,\n        {base},\n        \
             timeout: float = 60.0,\n        max_retries: int = 2,\n        headers: Mapping[str, str] | None = None,\n        \
             http_client: {http} | None = None,\n    ) -> None:\n        \
             token = token or os.environ.get(\"{}\")\n        \
             super().__init__(base_url, token, _CREDENTIAL, max_retries, headers)\n        \
             self._http = http_client or {http}(timeout=timeout)\n",
            self.variable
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
        let quoted: String = all.iter().map(|name| format!("    \"{name}\",\n")).collect();
        let names: String = ERRORS.iter().map(|name| format!("    {name},\n")).collect();
        let title = summary(&self.api.title, 90);
        format!(
            "{}\nfrom ._errors import (\n{names})\nfrom ._pages import AsyncPage, Page\nfrom ._values import OMIT\n\
             {clients}\n__all__ = [\n{quoted}]\n",
            docstring(&[if title.is_empty() { class.clone() } else { title }], 0)
        )
    }
}
