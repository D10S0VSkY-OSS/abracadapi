//! What makes the output a module: `go.mod` and `README.md`.

use abracadapi_plan::{guide, variable};

use crate::client::Client;

pub fn files(client: &Client, module: &str) -> [(String, String); 3] {
    [
        ("go.mod".to_owned(), format!("module {module}\n\ngo 1.24\n")),
        ("AGENTS.md".to_owned(), agents(client)),
        ("README.md".to_owned(), readme(client, module)),
    ]
}

fn agents(client: &Client) -> String {
    let find = "There is one file per group. To find an operation by its path: `grep -n '\"/items' *.go`. \
                What it\n  takes is in the struct that ends in `Params`, next to it.";
    guide(find, "`go vet ./...`", &variable(client.word, "token"))
}

const LOGIN: &str = "\
- A person can log in with their browser, in a program that runs on their machine:\n  \
`session, err := {package}.BrowserLogin{ClientID: \"...\"}.Ask(ctx)`, and then \
`{package}.WithTokenFunc(session.Token)`.\n  Keep `session.RefreshToken()` to do it only once.\n";

fn readme(client: &Client, module: &str) -> String {
    let package = client.package;
    let variable = variable(client.word, "token");
    let example = client.services.iter().find_map(|service| service.example.clone());
    let example = example.unwrap_or_else(|| "...".to_owned());
    let title = client.title().replace(['<', '>', '[', ']', '`', '#'], "");
    let base = match client.api.base_url {
        Some(_) => String::new(),
        None => format!("\n\t{package}.WithBaseURL(\"https://...\"),"),
    };
    let grant = match client.api.oauth {
        Some(_) => format!(
            "- `{package}.WithClientCredentials(id, secret)` asks for a token when it is needed, \
             and again when it expires.\n"
        ),
        None => String::new(),
    };
    let login = if client.api.login.is_some() { LOGIN } else { "" }.replace("{package}", package);
    format!(
        "# {title}\n\nGo client, written by [abracadapi](https://github.com/D10S0VSkY-OSS/abracadapi) \
         from the OpenAPI document.\nChanges made here are lost when it is written again.\n\n\
         ```go\nimport \"{module}\"\n\nclient, err := {package}.New({base}\n\t\
         {package}.WithToken(\"...\"), // or the variable {variable}\n)\n\
         result, err := client.{example}\n```\n\n\
         - Values that may be left out: `{package}.Some(3)`, or `{package}.Null[int64]()` to send null.\n\
         - Lists that come in pages: `for item, err := range page.All(ctx)` goes through all of them; \
         `page.Items` is only the first.\n\
         - Errors: `errors.Is(err, {package}.ErrNotFound)` and the rest. An `*{package}.APIError` has \
         the status, the headers and the body.\n\
         - Fields that the document does not mention are in `Extra`.\n\
         {grant}{login}\
         - Calls that are safe to repeat are tried again, twice by default (`{package}.WithMaxRetries`).\n  \
         A POST is safe when it carries an idempotency key: it is sent by itself if the document has one, or \
         with\n  `{package}.WithIdempotencyHeader`.\n\
         - The original response: `{package}.WithResponse(ctx, &response)`, with a `*http.Response`.\n\
         - A private certificate authority: `{package}.WithHTTPClient(&http.Client{{Transport: \
         &http.Transport{{Proxy: http.ProxyFromEnvironment, TLSClientConfig: &tls.Config{{RootCAs: \
         pool}}}}}})`.\n"
    )
}
