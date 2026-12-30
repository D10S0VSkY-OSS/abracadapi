//! What makes the output a project: `pyproject.toml` and `README.md`.

use abracadapi_plan::guide;
use abracadapi_spec::{Api, summary};

use crate::{client::Client, resource::Resource, text::string};

pub fn files(
    api: &Api,
    package: &str,
    client: &Client,
    resources: &[Resource],
) -> Vec<(String, String)> {
    let name = package.replace('_', "-");
    let title = summary(&api.title, 90);
    let title = if title.is_empty() { client.class.clone() } else { title };
    let about = string(&format!("Python client for {title}"));
    let project = format!(
        "[project]\nname = \"{name}\"\nversion = \"{}\"\ndescription = {about}\nreadme = \"README.md\"\n\
         requires-python = \">=3.12\"\ndependencies = [\"httpx>=0.27,<1\", \"pydantic>=2.10,<3\"]\n\n\
         [build-system]\nrequires = [\"hatchling\"]\nbuild-backend = \"hatchling.build\"\n\n\
         [tool.hatch.build.targets.wheel]\npackages = [\"{package}\"]\n\n[tool.ruff]\nline-length = 100\n",
        version(&api.version)
    );
    vec![
        ("pyproject.toml".to_owned(), project),
        ("README.md".to_owned(), readme(api, &title, client, resources)),
        ("AGENTS.md".to_owned(), agents(client)),
    ]
}

fn agents(client: &Client) -> String {
    let package = &client.package;
    let find = format!(
        "`{package}/resources/` has one file per group. To find an operation by its path:\n  \
         `grep -rn '\"/items' {package}/resources`. What it takes is in `{package}/params.py`, and what it \
         returns\n  in `{package}/models.py`."
    );
    guide(&find, "`ty check` or `mypy`", &client.variable)
}

const LOGIN: &str = "\
- A person can log in with their browser, in a program that runs on their machine:\n  \
`session = {package}.browser_login(\"the client id\")`, and then `{class}(token=session)`. Keep\n  \
`session.refresh_token` to do it only once.\n";

/// The version of the API when Python accepts it as a version.
fn version(text: &str) -> &str {
    let is_number = |part: &str| {
        !part.is_empty() && part.len() < 10 && part.chars().all(|c| c.is_ascii_digit())
    };
    if text.split('.').all(is_number) { text } else { "0.1.0" }
}

fn readme(api: &Api, title: &str, client: &Client, resources: &[Resource]) -> String {
    let Client { class, package, variable, .. } = client;
    let example = resources.iter().find_map(|one| one.example.clone());
    let example = example.unwrap_or_else(|| "...".to_owned());
    let title = title.replace(['<', '>', '[', ']', '`', '#'], "");
    let login = if api.login.is_some() { LOGIN } else { "" };
    let login = login.replace("{package}", package).replace("{class}", class);
    format!(
        "# {title}\n\nPython client, written by [abracadapi](https://github.com/D10S0VSkY-OSS/abracadapi) from the \
         OpenAPI document.\nChanges made here are lost when it is written again.\n\n```python\nfrom {package} import {class}\n\n\
         client = {class}(token=\"...\")  # or the variable {variable}\nresult = client.{example}\n```\n\n\
         Inside `async` code, the same methods with `await`:\n\n```python\nfrom {package} import Async{class}\n\n\
         async with Async{class}() as client:\n    result = await client.{example}\n```\n\n\
         - Lists that come in pages: `for item in result` goes through all of them; `result.items` is only the first.\n\
         - Errors: `NotFound`, `TooManyRequests` and the rest are `{package}.ApiError`.\n\
         - Calls that are safe to repeat are tried again, twice by default (`max_retries`). A POST is safe when it\n  \
         carries an idempotency key: it is sent by itself if the document has one, or with `idempotency_header`.\n\
         - The original responses: `with record_responses() as responses:`, from the same package.\n{login}"
    )
}
