//! Reads an OpenAPI 3.x document into operations and types.
//!
//! Definitions are read once and referenced by name. Nothing is expanded per
//! operation: that copying is what makes large documents slow elsewhere.

mod api;
mod document;
mod media;
mod operation;
mod parameter;
#[cfg(test)]
mod tests;
mod types;

pub use api::{Api, Auth};
pub use document::Document;
pub use media::{Body, BodyKind, Reply, ReplyKind};
pub use operation::Operation;
pub use parameter::{Location, Parameter, Style};
pub use types::{Field, Object, Type, component_name};
