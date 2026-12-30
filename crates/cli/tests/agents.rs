//! What a coding agent uses: `connect`, `--json` and documents that are at an address.

#[cfg(test)]
mod support;

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use serde_json::{Value, json};
use support::{Reply, SHOP, shop};

fn tool(folder: &Path, words: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_abracadapi")).args(words).current_dir(folder).output()
}

fn start() -> std::io::Result<tempfile::TempDir> {
    let folder = tempfile::tempdir()?;
    fs::copy(SHOP, folder.path().join("shop.yaml"))?;
    Ok(folder)
}

#[test]
fn the_servers_that_the_person_has_stay() {
    let folder = start().unwrap();
    let here = folder.path();
    let mine = json!({ "mcpServers": { "mine": { "command": "x" } }, "other": 1 });
    fs::write(here.join(".mcp.json"), mine.to_string()).unwrap();
    // Twice gives the same.
    for _ in 0..2 {
        let done = tool(here, &["connect", "shop.yaml", "--to", "claude"]).unwrap();
        assert!(done.status.success(), "{done:?}");
    }
    let all = fs::read_to_string(here.join(".mcp.json")).unwrap();
    let all: Value = serde_json::from_str(&all).unwrap();
    assert_eq!(all["other"], 1);
    assert_eq!(all["mcpServers"]["mine"]["command"], "x");
    let package = concat!("abracadapi@", env!("CARGO_PKG_VERSION"));
    let server = &all["mcpServers"]["shop"];
    assert_eq!(server["args"], json!([package, "mcp", "shop.yaml", "--name=shop"]));
    assert_eq!(server["env"], json!({ "SHOP_TOKEN": "${SHOP_TOKEN:-}" }));

    let another = ["connect", "shop.yaml", "--to", "claude", "--name", "mine"];
    assert!(!tool(here, &another).unwrap().status.success());
}

#[test]
fn a_file_of_settings_keeps_its_comments() {
    let folder = start().unwrap();
    let here = folder.path();
    fs::create_dir(here.join(".codex")).unwrap();
    let path = here.join(".codex/config.toml");
    fs::write(&path, "# mine\nmodel = \"x\"").unwrap();
    let words = ["connect", "shop.yaml", "--to", "codex", "--only", "it\"ems", "--allow-write"];
    assert!(!tool(here, &words).unwrap().status.success(), "there is no such tag");
    let words = ["connect", "shop.yaml", "--to", "codex", "--only", "items"];
    for _ in 0..2 {
        assert!(tool(here, &words).unwrap().status.success());
    }
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("# mine\nmodel = \"x\"\n\n[mcp_servers.shop]\n"), "{text}");
    assert!(text.contains("env_vars = [\"SHOP_TOKEN\"]\n"), "{text}");
    assert_eq!(text.matches("[mcp_servers.").count(), 1);
    // With other options, the person decides.
    assert!(!tool(here, &["connect", "shop.yaml", "--to", "codex"]).unwrap().status.success());
    assert_eq!(text, fs::read_to_string(&path).unwrap());
}

#[test]
fn an_agent_learns_the_program_itself() {
    let folder = tempfile::tempdir().unwrap();
    for (agent, place) in [("claude", ".claude"), ("codex", ".agents")] {
        assert!(tool(folder.path(), &["connect", "--to", agent]).unwrap().status.success());
        let skill = folder.path().join(place).join("skills/abracadapi/SKILL.md");
        assert!(fs::read_to_string(skill).unwrap().starts_with("---\nname: abracadapi\n"));
    }
}

#[test]
fn a_document_at_an_address_is_saved_and_the_result_is_json() {
    let folder = tempfile::tempdir().unwrap();
    let here = folder.path();
    let document = fs::read_to_string(SHOP).unwrap();
    let new = document.replace("created_at", "made_at");
    let replies = [&document, &new, &new].map(|text| Reply::ok(text));
    let (url, _requests) =
        shop([Reply::new("302 Found\r\nlocation: /", "")].into_iter().chain(replies).collect());
    let read = |output: Output| -> Value {
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let built = read(tool(here, &["--json", "build", &url, "--out", "sdk"]).unwrap());
    assert_eq!((&built["operations"], &built["path"]), (&json!(7), &json!("sdk")));
    assert_eq!(fs::read_to_string(here.join("openapi.yaml")).unwrap(), document);
    // The new one does not take the place of the old one without saying what changes.
    assert!(!tool(here, &["build", &url, "--out", "sdk"]).unwrap().status.success());
    let updated = read(tool(here, &["update", "--from", &url, "--json"]).unwrap());
    assert_eq!((&updated["breaking"], &updated["next_version"]), (&json!(true), &json!("2.0.0")));
    assert!(updated["written"][0]["path"].as_str().unwrap().ends_with("sdk"));
}

#[test]
fn a_server_without_a_host_is_where_the_document_is() {
    let paths = json!({ "/pets": { "get": { "responses": { "200": { "description": "" } } } } });
    let info = json!({ "title": "Pets", "version": "1" });
    let servers = json!([{ "url": "/api/{v}", "variables": { "v": { "default": "v3" } } }]);
    let new = json!({ "openapi": "3.0.4", "info": info, "servers": servers, "paths": paths });
    let old = json!({ "swagger": "2.0", "info": info, "basePath": "/api/v3", "paths": paths });
    for document in [new, old].map(|one| one.to_string()) {
        let folder = tempfile::tempdir().unwrap();
        let here = folder.path();
        // The host is the one that gives the document, after going from one to another.
        let (host, _requests) = shop(vec![Reply::ok(&document)]);
        let head = format!("302 Found\r\nlocation: {host}/x/openapi.json");
        let (first, _requests) = shop(vec![Reply::new(&head, "")]);
        let done = tool(here, &["skill", &first, "--out", "pets"]).unwrap();
        assert!(done.status.success(), "{done:?}");
        let skill = fs::read_to_string(here.join("pets/SKILL.md")).unwrap();
        assert!(skill.contains(&format!("{host}/api/v3")), "{skill}");
        // The copy knows it too, and it serves for the next time.
        let next = ["connect", "openapi.json", "--to", "claude"];
        assert!(tool(here, &next).unwrap().status.success());

        fs::write(here.join("file.json"), &document).unwrap();
        for (command, option) in
            [("skill", "--out=x"), ("mcp", "--name=x"), ("connect", "--to=claude")]
        {
            let done = tool(here, &[command, "file.json", option]).unwrap();
            let said = String::from_utf8_lossy(&done.stderr);
            assert!(!done.status.success() && said.contains("pass --base-url"), "{said}");
        }
    }
}
