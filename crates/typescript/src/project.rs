//! What makes the output a project: `package.json`, `tsconfig.json` and `README.md`.

use abracadapi_plan::guide;
use abracadapi_spec::Api;
use serde_json::Value;

use crate::{client::Client, resource::Resource};

const CHECKED: &str = "\
- Each answer is checked while the program runs: one that does not match the document is an\n  \
`UnexpectedReply` that says which field, and has the answer in `body`. New fields and new values\n  \
of a list of texts are fine, and so is `null` in an optional field.\n";

const LOGIN: &str = "\
- A person can log in with their browser, in a program that runs on their machine. Keep\n  \
`session.refreshToken` to do it only once:\n\n\
```ts\nimport { browserLogin } from \"{package}/login\";\n\n\
const session = await browserLogin({ clientId: \"...\" });\n\
const client = new {class}({ token: session.token });\n```\n";

pub fn files(
    api: &Api,
    package: &str,
    client: &Client,
    resources: &[Resource],
    is_checked: bool,
) -> [(String, String); 5] {
    [
        ("package.json", manifest(api, package, client)),
        ("tsconfig.json", include_str!("../project/tsconfig.json").to_owned()),
        (".gitignore", "dist/\nnode_modules/\n".to_owned()),
        ("AGENTS.md", agents(client)),
        ("README.md", readme(api, package, client, resources, is_checked)),
    ]
    .map(|(name, text)| (name.to_owned(), text))
}

fn agents(client: &Client) -> String {
    let find = "`src/resources/` has one file per group, with what each operation takes. To find one by \
                its\n  path: `grep -rn '/items' src/resources`. What it returns is in `src/models.ts`.";
    guide(find, "`tsc --noEmit`", &client.variable)
}

fn manifest(api: &Api, package: &str, client: &Client) -> String {
    let login = if api.login.is_some() {
        ",\n\t\t\"./login\": {\n\t\t\t\"types\": \"./dist/login.d.ts\",\n\
         \t\t\t\"default\": \"./dist/login.js\"\n\t\t}"
    } else {
        ""
    };
    let about = Value::String(format!("TypeScript client for {}", client.title()));
    format!(
        "{{\n\t\"name\": \"{package}\",\n\t\"version\": \"{}\",\n\t\"description\": {about},\n\
         \t\"type\": \"module\",\n\t\"exports\": {{\n\t\t\".\": {{\n\
         \t\t\t\"types\": \"./dist/index.d.ts\",\n\t\t\t\"default\": \"./dist/index.js\"\n\
         \t\t}}{login}\n\t}},\n\t\"types\": \"./dist/index.d.ts\",\n\t\"files\": [\n\t\t\"dist\"\n\t],\n\
         \t\"sideEffects\": false,\n\t\"engines\": {{\n\t\t\"node\": \">=20.3\"\n\t}},\n\
         \t\"scripts\": {{\n\t\t\"build\": \"tsc\"\n\t}},\n\t\"devDependencies\": {{\n\
         \t\t\"typescript\": \"7.1.2\"\n\t}}\n}}\n",
        version(&api.version)
    )
}

/// The version of the API with its three numbers, when it has numbers.
fn version(text: &str) -> String {
    let mut numbers: Vec<u32> = Vec::new();
    for part in text.trim_start_matches('v').split('.') {
        let Ok(number) = part.parse() else { return "0.1.0".to_owned() };
        numbers.push(number);
    }
    numbers.resize(3, 0);
    numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(".")
}

fn readme(
    api: &Api,
    package: &str,
    client: &Client,
    resources: &[Resource],
    is_checked: bool,
) -> String {
    let title = client
        .title()
        .replace(['<', '>', '[', ']', '`', '#', '\\', '!', '*'], "")
        .replace('_', "\\_");
    let example = resources.iter().find_map(|one| one.example.as_ref());
    let call = example.map_or("...", |(call, _)| call);
    let pages = match example {
        Some((_, true)) => format!(
            "Lists come in pages. This goes through all of them, and `items` has only the first:\n\n\
             ```ts\nfor await (const item of await client.{call}) {{\n\tconsole.log(item);\n}}\n```\n\n"
        ),
        _ => String::new(),
    };
    let login = if api.login.is_some() { LOGIN } else { "" };
    let login = login.replace("{class}", &client.class).replace("{package}", package);
    include_str!("../project/README.md")
        .replace("{client}", &new_client(client))
        .replace("{call}", call)
        .replace("{class}", &client.class)
        .replace("{package}", package)
        .replace("{checks}", if is_checked { CHECKED } else { "" })
        .replace("{pages}", &pages)
        .replace("{login}", &login)
        .replace("{title}", &title)
}

/// The first lines of the example.
fn new_client(client: &Client) -> String {
    let Client { class, variable, needs_address, .. } = client;
    let start = format!("const client = new {class}({{");
    // A name this long goes in its own line, as the formatter writes it.
    let (start, tabs) = match start.len() <= 80 {
        true => (start, ""),
        false => (format!("const client =\n\tnew {class}({{"), "\t"),
    };
    let address = format!("{tabs}\tbaseUrl: \"https://...\",\n");
    let address = if *needs_address { &address } else { "" };
    format!("{start}\n{address}{tabs}\ttoken: \"...\", // or the variable {variable}\n{tabs}}});")
}
