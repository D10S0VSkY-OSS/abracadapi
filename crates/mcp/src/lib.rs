//! Serves an OpenAPI document as MCP tools over standard input and output, or over HTTP.

mod catalog;
mod http;
mod schema;
mod search;
mod server;

use abracadapi_call::Target;
use abracadapi_spec::Api;
use anyhow::Result;
use rmcp::{ServiceExt, transport::stdio};

pub use catalog::{Catalog, ToolMode};
pub use http::Door;

/// What the agent may see and do.
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub mode: ToolMode,
    /// Also offers the operations that create, change or delete.
    pub allow_write: bool,
    /// Only the operations with one of these tags. Empty means all.
    pub only: Vec<String>,
    /// Lets a path value contain `/`. The API may read it as another path.
    pub allow_path_slashes: bool,
}

/// Serves until the client goes away or, with a door, until the program is stopped.
pub async fn serve(api: Api, target: Target, options: &Options, door: Option<Door>) -> Result<()> {
    let server = server::Server::new(Catalog::new(api, options)?, target);
    if let Some(door) = door {
        return http::serve(server, door).await;
    }
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}
