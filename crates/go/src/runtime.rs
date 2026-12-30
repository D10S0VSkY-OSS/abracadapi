//! The parts of the SDK that do not depend on the API.

use std::collections::BTreeSet;

use crate::text::HEADER;

macro_rules! sources {
    ($($name:literal),+ $(,)?) => {
        &[$(($name, include_str!(concat!("../runtime/", $name)))),+]
    };
}

const ALWAYS: &[(&str, &str)] = sources![
    "connection.go",
    "credentials.go",
    "errors.go",
    "optional.go",
    "options.go",
    "request.go",
    "response.go",
    "scan.go",
    "send.go",
    "values.go",
    "watch.go",
];

/// Only when something uses them: the linters of Go refuse code that nobody calls.
const SOMETIMES: &[(&str, &str)] = sources![
    "aws.go",
    "browser_login.go",
    "choice.go",
    "cursor.go",
    "decode.go",
    "events.go",
    "fields.go",
    "links.go",
    "login_callback.go",
    "multipart.go",
    "names.go",
    "oauth.go",
    "pages.go",
    "time.go",
    "union.go",
    "upload.go",
];

/// The names of the files, without `.go`, and of those that depend on the API.
pub fn files() -> Vec<&'static str> {
    let all = ALWAYS.iter().chain(SOMETIMES).map(|(name, _)| name.trim_end_matches(".go"));
    all.chain(["client", "types", "params"]).collect()
}

/// The exported names of the package that are not of the API.
pub fn names() -> Vec<&'static str> {
    let texts = ALWAYS.iter().chain(SOMETIMES).flat_map(|(_, text)| text.lines());
    let found = texts.filter_map(|line| {
        let start =
            ["type ", "func ", "\tErr"].into_iter().find(|start| line.starts_with(start))?;
        let line = line.strip_prefix(start.trim_start_matches("\tErr"))?.trim_start();
        line.split(|c: char| !c.is_ascii_alphanumeric()).next()
    });
    let found = found.filter(|name| name.starts_with(|c: char| c.is_ascii_uppercase()));
    found.chain(["Client", "New", "WithToken"]).collect()
}

/// The files that an SDK needs, with the name of its package.
pub fn write(package: &str, used: &BTreeSet<&'static str>) -> Vec<(String, String)> {
    let used = SOMETIMES.iter().filter(|(name, _)| used.contains(name));
    let one = |(name, text): &(&str, &str)| {
        let text = text.replacen("package sdk", &format!("package {package}"), 1);
        ((*name).to_owned(), format!("{HEADER}{text}"))
    };
    ALWAYS.iter().chain(used).map(one).collect()
}
