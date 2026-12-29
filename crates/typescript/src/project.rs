//! What makes the output a project: `package.json`, `tsconfig.json` and `README.md`.

use api2sdk_spec::Api;
use serde_json::Value;

use crate::{client::Client, resource::Resource};

pub fn files(
    api: &Api,
    package: &str,
    client: &Client,
    resources: &[Resource],
) -> [(String, String); 4] {
    [
        ("package.json", manifest(api, package, client)),
        ("tsconfig.json", include_str!("../project/tsconfig.json").to_owned()),
        (".gitignore", "dist/\nnode_modules/\n".to_owned()),
        ("README.md", readme(package, client, resources)),
    ]
    .map(|(name, text)| (name.to_owned(), text))
}

fn manifest(api: &Api, package: &str, client: &Client) -> String {
    let about = Value::String(format!("TypeScript client for {}", client.title()));
    format!(
        "{{\n\t\"name\": \"{package}\",\n\t\"version\": \"{}\",\n\t\"description\": {about},\n\
         \t\"type\": \"module\",\n\t\"exports\": {{\n\t\t\".\": {{\n\
         \t\t\t\"types\": \"./dist/index.d.ts\",\n\t\t\t\"default\": \"./dist/index.js\"\n\
         \t\t}}\n\t}},\n\t\"types\": \"./dist/index.d.ts\",\n\t\"files\": [\n\t\t\"dist\"\n\t],\n\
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

fn readme(package: &str, client: &Client, resources: &[Resource]) -> String {
    let title = client
        .title()
        .replace(['<', '>', '[', ']', '`', '#', '\\', '!', '*'], "")
        .replace('_', "\\_");
    let example = resources
        .iter()
        .find_map(|one| one.example.as_ref().map(|(call, is_list)| (one, call, *is_list)));
    let call =
        example.map_or("...".to_owned(), |(one, call, _)| format!("{}.{call}()", one.attribute));
    let pages = match example {
        Some((_, _, true)) => format!(
            "Lists come in pages. This goes through all of them, and `items` has only the first:\n\n\
             ```ts\nfor await (const item of await client.{call}) {{\n\tconsole.log(item);\n}}\n```\n\n"
        ),
        _ => String::new(),
    };
    let Client { class, variable, needs_address, .. } = client;
    let address = if *needs_address { "\tbaseUrl: \"https://...\",\n" } else { "" };
    include_str!("../project/README.md")
        .replace("{address}", address)
        .replace("{call}", &call)
        .replace("{class}", class)
        .replace("{package}", package)
        .replace("{variable}", variable)
        .replace("{pages}", &pages)
        .replace("{title}", &title)
}
