//! Calls the operations of an OpenAPI document without generated code.

mod arguments;
mod download;
mod encode;
/// The same signature that the Rust SDK has.
mod aws {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../rust/runtime/aws.rs"));

    #[cfg(test)]
    mod tests {
        include!("aws_tests.rs");
    }
}
/// The login that the Rust SDK has.
mod flow {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../rust/runtime/flow.rs"));
}
mod http;
mod login;
mod oauth;
mod request;
mod session;

pub use arguments::{Arguments, BODY};
pub use download::download;
pub use flow::open;
pub use http::{Answer, Settings, Target};
pub use login::{Asking, login};
pub use oauth::Grant;
pub use request::{Part, Payload, Request};
pub use session::Session;
