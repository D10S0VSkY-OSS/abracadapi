//! What makes the output a crate: `Cargo.toml` and `README.md`.

use abracadapi_plan::guide;
use abracadapi_spec::Api;

use crate::{client::Client, resource::Resource, text::string};

pub fn files(api: &Api, client: &Client, resources: &[Resource]) -> [(String, String); 3] {
    let about = string(&format!("Rust client for {}", client.title));
    // The same library that `rustls` uses here.
    let aws =
        "aws-lc-rs = { version = \"1\", default-features = false, features = [\"aws-lc-sys\"] }\n";
    let has_login = api.login.is_some();
    let aws = if client.is_signed() || has_login { aws } else { "" };
    let base64 = if has_login { "base64 = \"0.22\"\n" } else { "" };
    let http = if client.is_signed() { "http = \"1\"\n" } else { "" };
    let tokio = if has_login { "\"io-util\", \"net\", " } else { "" };
    let manifest = format!(
        "[package]\nname = \"{}\"\nversion = \"{}\"\ndescription = {about}\nreadme = \"README.md\"\n\
         edition = \"2024\"\nrust-version = \"1.88\"\n\n[dependencies]\n{aws}{base64}{http}\
         reqwest = {{ version = \"0.13\", default-features = false, features = [\n    \
         \"gzip\",\n    \"http2\",\n    \"multipart\",\n    \"rustls\",\n    \"system-proxy\",\n] }}\n\
         serde = {{ version = \"1\", features = [\"derive\"] }}\nserde_json = \"1\"\n\
         tokio = {{ version = \"1\", default-features = false, features = [{tokio}\"rt\", \"sync\", \"time\"] }}\n",
        client.package,
        semver(&api.version),
    );
    [
        ("Cargo.toml".to_owned(), manifest),
        ("AGENTS.md".to_owned(), agents(client)),
        ("README.md".to_owned(), readme(api, client, resources)),
    ]
}

const LOGIN: &str = "\
- A person can log in with their browser, in a program that runs on their machine: \
`let session =\n  {class}::browser_login().client_id(\"...\").ask().await?`, and then \
`.token_from(session.source())` instead of `.token`.\n  Keep `session.refresh_token()` to do it only \
once.\n";

/// The version of the API as Cargo takes it: `1.0` is `1.0.0`.
fn semver(text: &str) -> String {
    let numbers: Option<Vec<u32>> = text.split('.').map(|part| part.parse().ok()).collect();
    match numbers.as_deref() {
        Some([major]) => format!("{major}.0.0"),
        Some([major, minor]) => format!("{major}.{minor}.0"),
        Some([major, minor, patch]) => format!("{major}.{minor}.{patch}"),
        _ => "0.1.0".to_owned(),
    }
}

fn agents(client: &Client) -> String {
    let find = "`src/resources/` has one file per group. To find an operation by its path:\n  \
                `grep -rn '\"/items' src/resources`. What it takes is in `src/params.rs`, and what it \
                returns in\n  `src/models.rs`.";
    guide(find, "`cargo check`", &client.variable)
}

fn readme(api: &Api, client: &Client, resources: &[Resource]) -> String {
    let Client { class, package, variable, .. } = client;
    let title = client.title.replace(['<', '>', '[', ']', '`', '#'], "");
    let base = if client.base_url.is_some() { "" } else { "\"https://...\"" };
    let example = resources.iter().find_map(|one| one.example.as_deref());
    let example = example.unwrap_or("group().function(...)");
    let login = if api.login.is_some() { LOGIN } else { "" }.replace("{class}", class);
    format!(
        "# {title}\n\nRust client, written by [abracadapi](https://github.com/D10S0VSkY-OSS/abracadapi) from the \
         OpenAPI document.\nChanges made here are lost when it is written again.\n\n```rust\nuse {package}::{class};\n\n\
         // Or the variable {variable}.\nlet client = {class}::builder({base}).token(\"...\").build()?;\n\
         let result = client.{example}.await?;\n```\n\n\
         - What a call takes is in `params`: `..Default::default()` leaves out the rest, or `..Name::new(...)` when\n  \
         some fields are required. `None` is not sent; where `null` is allowed, `Some(None)` sends it.\n\
         - Lists that come in pages: `while let Some(item) = page.next().await` goes through all of them, and\n  \
         `page.items` has only the first page.\n\
         - Errors: `error.is_not_found()` and the rest, or `Error::Api(error)` with its `status` and `body`.\n\
         - Calls that are safe to repeat are tried again, twice by default (`max_retries`). A POST is safe when it\n  \
         carries an idempotency key: it is sent by itself if the document has one, or with `idempotency_header`.\n\
         - The original response: `let (result, head) = {package}::with_response(call).await`.\n{login}\
         - A private CA: `.http_client({package}::reqwest::Client::builder().tls_certs_merge([certificate]))`.\n\
         - It needs Tokio. A copy of the client shares its connections.\n"
    )
}
