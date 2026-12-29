use abracadapi_spec::{Body, Location, Operation, Parameter};
use anyhow::{Result, bail};
use serde_json::{Map, Value};

pub const BODY: &str = "body";

/// The arguments of a tool: one per parameter, plus `body`.
#[derive(Debug)]
pub struct Arguments {
    /// The argument name of each parameter, in the order of the operation.
    pub names: Vec<String>,
}

impl Arguments {
    pub fn new(operation: &Operation) -> Self {
        let mut names: Vec<String> = Vec::new();
        for parameter in &operation.parameters {
            let taken =
                |name: &String| names.contains(name) || (name == BODY && operation.body.is_some());
            let name = Some(parameter.name.clone()).filter(|name| !taken(name));
            let named = || format!("{}_{}", parameter.name, place(parameter.location));
            names.push(name.unwrap_or_else(named));
        }
        Self { names }
    }

    pub fn each<'a>(
        &'a self,
        operation: &'a Operation,
    ) -> impl Iterator<Item = (&'a str, &'a Parameter)> {
        self.names.iter().map(String::as_str).zip(&operation.parameters)
    }

    /// Says what is missing or unknown, so that the agent can correct the call.
    pub fn check(&self, operation: &Operation, given: &Map<String, Value>) -> Result<()> {
        let required = self.each(operation).filter(|(_, parameter)| parameter.required);
        let body = operation.body.as_ref().filter(|body| body.required).map(|_: &Body| BODY);
        let required = required.map(|(name, _)| name).chain(body);
        let missing: Vec<&str> = required.filter(|name| !given.contains_key(*name)).collect();
        if !missing.is_empty() {
            bail!("missing arguments: {}", missing.join(", "));
        }
        let known = |name: &str| {
            self.names.iter().any(|own| own == name) || (name == BODY && operation.body.is_some())
        };
        let unknown: Vec<&str> =
            given.keys().map(String::as_str).filter(|name| !known(name)).collect();
        if !unknown.is_empty() {
            let accepted = operation.body.as_ref().map(|_| BODY.to_owned());
            let accepted: Vec<String> = self.names.iter().cloned().chain(accepted).collect();
            bail!("unknown arguments: {} (accepted: {})", unknown.join(", "), accepted.join(", "));
        }
        Ok(())
    }
}

fn place(location: Location) -> &'static str {
    match location {
        Location::Path => "path",
        Location::Query => "query",
        Location::Header => "header",
        Location::Cookie => "cookie",
    }
}
