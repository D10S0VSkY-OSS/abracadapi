use api2sdk_spec::outline;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
        JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
        Tool, ToolAnnotations,
    },
    service::RequestContext,
};
use serde_json::{Map, Value, json};

use crate::{
    Catalog, Target,
    catalog::Entry,
    http::Answer,
    request::Request,
    schema::{self, shorten},
};

/// Results of one search.
const RESULTS: usize = 8;

pub struct Server {
    catalog: Catalog,
    target: Target,
    tools: Vec<Tool>,
}

impl Server {
    pub fn new(catalog: Catalog, target: Target) -> Self {
        let tools = if catalog.searchable { search_tools(&catalog) } else { all_tools(&catalog) };
        Self { catalog, target, tools }
    }

    async fn run(&self, name: &str, given: Map<String, Value>) -> Result<Answer> {
        let text = |key: &str| given.get(key).and_then(Value::as_str).unwrap_or_default();
        if !self.catalog.searchable {
            return self.call(name, given).await;
        }
        match name {
            "search" => Ok(answer(&self.search(text("query")))),
            "describe" => Ok(answer(&self.describe(self.find(text("operation"))?))),
            "call" => {
                let arguments = match given.get("arguments") {
                    None | Some(Value::Null) => Map::new(),
                    Some(Value::Object(map)) => map.clone(),
                    Some(_) => bail!("`arguments` must be an object"),
                };
                self.call(text("operation"), arguments).await
            }
            other => bail!("there is no tool called {other}"),
        }
    }

    fn find(&self, name: &str) -> Result<&Entry> {
        let hint = || format!("there is no operation called {name:?}: use `search` to find it");
        self.catalog.find(name).with_context(hint)
    }

    async fn call(&self, name: &str, given: Map<String, Value>) -> Result<Answer> {
        let entry = self.find(name)?;
        self.target.send(Request::new(entry, &given, self.catalog.allow_path_slashes)?).await
    }

    fn search(&self, query: &str) -> Value {
        let found = self.catalog.index.search(query, RESULTS);
        let found = found.into_iter().filter_map(|position| self.catalog.entries.get(position));
        let one = |entry: &Entry| {
            let operation = &entry.operation;
            json!({
                "operation": entry.name,
                "call": format!("{} {}", operation.method, operation.path),
                "summary": title(entry),
            })
        };
        found.map(one).collect()
    }

    fn describe(&self, entry: &Entry) -> Value {
        json!({
            "operation": entry.name,
            "call": format!("{} {}", entry.operation.method, entry.operation.path),
            "description": description(entry),
            "arguments": schema::of_arguments(&self.catalog.api.document, entry),
            "returns": outline::of_reply(&self.catalog.api.document, &entry.operation, 2),
        })
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        let api = &self.catalog.api;
        let mut help = format!("{} {}.", api.title, api.version);
        if self.catalog.searchable {
            let total = self.catalog.entries.len();
            help.push_str(&format!(
                " It has {total} operations: `search` for one, `describe` it, then `call` it."
            ));
        }
        if self.catalog.hidden_writes > 0 {
            help.push_str(" Read-only: operations that change data are not available.");
        }
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("api2sdk", env!("CARGO_PKG_VERSION")))
            .with_instructions(help)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools.clone()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let done = self.run(&request.name, request.arguments.unwrap_or_default()).await;
        let done = done.unwrap_or_else(|error| Answer { ok: false, text: format!("{error:#}") });
        let content = vec![ContentBlock::text(done.text)];
        let result =
            if done.ok { CallToolResult::success(content) } else { CallToolResult::error(content) };
        Ok(result.into())
    }
}

fn answer(value: &Value) -> Answer {
    Answer { ok: true, text: value.to_string() }
}

fn title(entry: &Entry) -> String {
    let operation = &entry.operation;
    let text = [&operation.summary, &operation.description].into_iter().find(|t| !t.is_empty());
    let line = text.and_then(|text| text.lines().next()).unwrap_or_default();
    shorten(line)
}

fn description(entry: &Entry) -> String {
    let operation = &entry.operation;
    let old = if operation.deprecated { "Deprecated." } else { "" };
    let mut parts = vec![old.to_owned(), operation.summary.clone()];
    parts.push(shorten(&operation.description));
    parts.retain(|part| !part.is_empty());
    parts.dedup();
    parts.join("\n")
}

fn annotations(entry: &Entry) -> ToolAnnotations {
    let method = entry.operation.method.as_str();
    ToolAnnotations::new()
        .read_only(entry.operation.is_read_only())
        .destructive(matches!(method, "DELETE" | "PUT" | "PATCH" | "POST"))
        .idempotent(matches!(method, "GET" | "HEAD" | "PUT" | "DELETE" | "OPTIONS"))
        .open_world(true)
}

fn all_tools(catalog: &Catalog) -> Vec<Tool> {
    let tool = |entry: &Entry| {
        let schema = schema::of_arguments(&catalog.api.document, entry);
        Tool::new(entry.name.clone(), description(entry), Arc::new(schema))
            .with_annotations(annotations(entry))
    };
    catalog.entries.iter().map(tool).collect()
}

fn search_tools(catalog: &Catalog) -> Vec<Tool> {
    let api = if catalog.api.title.is_empty() { "the API" } else { &catalog.api.title };
    let text = |about: &str| json!({ "type": "string", "description": about });
    let operation = || text("The name that `search` returned");
    let tool = |name: &'static str, about: String, properties: Value, required: Value| {
        let schema = json!({ "type": "object", "properties": properties, "required": required });
        let schema: JsonObject = schema.as_object().cloned().unwrap_or_default();
        Tool::new(name, about, Arc::new(schema))
    };
    let writes = catalog.entries.iter().any(|entry| !entry.operation.is_read_only());
    let free = || ToolAnnotations::new().read_only(true).open_world(false);
    vec![
        tool(
            "search",
            format!("Find operations of {api} from a few words, such as \"create a customer\"."),
            json!({ "query": text("What you want to do") }),
            json!(["query"]),
        )
        .with_annotations(free()),
        tool(
            "describe",
            "The arguments that an operation takes and what it returns.".to_owned(),
            json!({ "operation": operation() }),
            json!(["operation"]),
        )
        .with_annotations(free()),
        tool(
            "call",
            format!("Run an operation of {api}. `describe` it first to know its arguments."),
            json!({
                "operation": operation(),
                "arguments": { "type": "object", "description": "As `describe` says" },
            }),
            json!(["operation"]),
        )
        .with_annotations(
            ToolAnnotations::new().read_only(!writes).destructive(writes).open_world(true),
        ),
    ]
}
