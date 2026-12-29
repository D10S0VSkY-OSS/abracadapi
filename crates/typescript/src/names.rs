//! Names that the language accepts and that generated code does not use for something else.

use abracadapi_plan::{Scope, snake};
use abracadapi_spec::without_accents;

pub const ERRORS: [&str; 11] = [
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

/// The other types that generated files mention.
const TYPES: [&str; 14] = [
    "ArrayBuffer",
    "AsyncGenerator",
    "Blob",
    "CallOptions",
    "Connection",
    "Dict",
    "Fetch",
    "Page",
    "Promise",
    "Record",
    "Token",
    "Uint8Array",
    "Upload",
    "URL",
];

/// Words that cannot name a variable, and the variables of a method.
const WORDS: [&str; 59] = [
    "arguments",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "eval",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "inputs",
    "instanceof",
    "interface",
    "let",
    "models",
    "new",
    "null",
    "of",
    "options",
    "package",
    "params",
    "private",
    "protected",
    "public",
    "record",
    "return",
    "segment",
    "static",
    "styled",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "globalThis",
];

/// Modules of Node: a package with one of these names could never be imported.
const MODULES: &str = " assert buffer cluster console constants crypto dgram dns domain events fs \
    http http2 https inspector module net os path perf-hooks process punycode querystring quic \
    readline repl sea sqlite stream string-decoder sys test timers tls trace-events tty url util \
    v8 vm wasi worker-threads zlib ";

/// The name in the registry: `my-shop`, or `@group/my-shop` when somebody asks for it.
pub fn package(text: &str) -> String {
    let clean = |text: &str| kebab(&without_accents(text)).chars().take(100).collect::<String>();
    if let Some((group, name)) = text.strip_prefix('@').and_then(|text| text.split_once('/')) {
        return format!("@{}/{}", clean(group), clean(name));
    }
    let name = clean(text);
    if MODULES.contains(&format!(" {name} ")) { format!("{name}-api") } else { name }
}

pub fn kebab(text: &str) -> String {
    snake(text).trim_end_matches('_').replace('_', "-")
}

/// The types of an SDK, which anybody can import from the package.
pub fn of_types() -> Scope {
    Scope::new(&[&ERRORS, &TYPES])
}

/// The members of a class.
pub fn of_class() -> Scope {
    // Something with a `then` is a promise for the language.
    Scope::new(&[&["constructor", "then"]])
}

/// The arguments of a method.
pub fn of_method() -> Scope {
    Scope::new(&[&WORDS])
}

/// The values of a method that go in one object, which is not a promise either.
pub fn of_params() -> Scope {
    Scope::new(&[&["then"]])
}

/// The options of a client that are not a credential.
pub fn of_options() -> Scope {
    let own = ["baseUrl", "timeout", "maxRetries", "headers", "fetch"];
    Scope::new(&[&own, &["clientId", "clientSecret", "scopes", "tokenUrl", "idempotencyHeader"]])
}
