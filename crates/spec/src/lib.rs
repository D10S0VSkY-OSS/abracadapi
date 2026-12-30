//! Reads an OpenAPI document into operations and types.
//!
//! Definitions are read once and referenced by name. Nothing is expanded per
//! operation: that copying is what makes large documents slow elsewhere.

mod api;
mod auth;
mod aws;
mod document;
mod media;
mod names;
mod operation;
pub mod outline;
mod parameter;
mod prose;
mod swagger;
#[cfg(test)]
mod tests;
mod types;
mod yaml;

pub use api::Api;
pub use auth::{Auth, Credential, Login, OAuth};
pub use aws::region;
pub use document::Document;
pub use media::{Body, BodyKind, Reply, ReplyKind};
pub use names::Name;
pub use operation::{Operation, fixed_parts, is_version};
pub use parameter::{Location, Parameter, Style};
pub use prose::{digest, is_hidden, summary, without_accents};
pub use types::{Field, Object, Type, component_name};
