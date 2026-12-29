//! Serves an OpenAPI document as MCP tools over standard input and output.

mod catalog;
mod schema;
mod search;
mod server;

use abracadapi_call::Target;
use abracadapi_spec::Api;
use anyhow::Result;
use rmcp::{ServiceExt, transport::stdio};

pub use catalog::{Catalog, ToolMode};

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

/// Serves until the client goes away.
pub async fn serve(api: Api, target: Target, options: &Options) -> Result<()> {
    let server = server::Server::new(Catalog::new(api, options)?, target);
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}
