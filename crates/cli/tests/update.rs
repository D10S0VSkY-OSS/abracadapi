//! The second day: the document changes, and everything is written again.

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const SHOP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/shop.yaml");

fn tool(folder: &Path, words: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_abracadapi")).args(words).current_dir(folder).output()
}

fn text(output: &Output) -> String {
    let all = [&output.stdout[..], &output.stderr[..]].concat();
    String::from_utf8_lossy(&all).into_owned()
}

#[test]
fn update_repeats_every_command_with_the_new_document() {
    let folder = tempfile::tempdir().unwrap();
    let here = folder.path();
    let document = fs::read_to_string(SHOP).unwrap();
    fs::write(here.join("shop.yaml"), &document).unwrap();
    fs::write(here.join("new.yaml"), document.replace("created_at", "made_at")).unwrap();
    let writes = [
        &["build", "shop.yaml", "--out", "sdk/python", "--package", "store"][..],
        &["build", "shop.yaml", "--out", "sdk/go", "--lang", "go", "--package-version", "1.4.0"],
        &["skill", "shop.yaml", "--out", "skills/shop", "--only", "items"],
        &["cli", "shop.yaml", "--out", "bin/shop", "--allow-write"],
    ];
    fs::create_dir(here.join("bin")).unwrap();
    for words in writes {
        let output = tool(here, words).unwrap();
        assert!(output.status.success(), "{}", text(&output));
    }

    let output = tool(here, &["update", "--from", "new.yaml"]).unwrap();
    let said = text(&output);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("Next version: **2.0.0**"), "{said}");
    assert!(said.contains("- `Item.created_at` was removed"), "{said}");
    assert!(fs::read_to_string(here.join("shop.yaml")).unwrap().contains("made_at"));
    let models = fs::read_to_string(here.join("sdk/python/store/models.py")).unwrap();
    assert!(models.contains("made_at") && !models.contains("created_at"));
    let project = fs::read_to_string(here.join("sdk/python/pyproject.toml")).unwrap();
    assert!(project.contains("version = \"2.0.0\""), "{project}");
    let mark = fs::read_to_string(here.join("sdk/go/.abracadapi")).unwrap();
    assert!(mark.contains("--package-version=2.0.0"), "{mark}");
    assert!(!fs::read_to_string(here.join("skills/shop/SKILL.md")).unwrap().contains("chat"));
    let name = format!("bin/shop{}", std::env::consts::EXE_SUFFIX);
    let help = Command::new(here.join(name)).args(["items", "delete", "--help"]).output().unwrap();
    assert!(help.status.success());

    // Nothing else changes when it is done again.
    let before = fs::read_to_string(here.join("sdk/python/.abracadapi")).unwrap();
    let output = tool(here, &["update", "--from", "new.yaml"]).unwrap();
    assert!(text(&output).starts_with("Nothing changes"), "{}", text(&output));
    assert_eq!(before, fs::read_to_string(here.join("sdk/python/.abracadapi")).unwrap());
}

#[test]
fn a_bad_document_leaves_everything_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let here = folder.path();
    fs::copy(SHOP, here.join("shop.yaml")).unwrap();
    assert!(tool(here, &["build", "shop.yaml", "--out", "sdk"]).unwrap().status.success());
    for bad in ["<html>404</html>", "openapi: 3.0.0"] {
        fs::write(here.join("bad.yaml"), bad).unwrap();
        assert!(!tool(here, &["update", "--from", "bad.yaml"]).unwrap().status.success());
        let document = fs::read(here.join("shop.yaml")).unwrap();
        assert_eq!(document, fs::read(SHOP).unwrap());
    }
}

#[test]
fn a_recipe_can_only_write_its_own_folder() {
    let folder = tempfile::tempdir().unwrap();
    let here = folder.path();
    fs::copy(SHOP, here.join("shop.yaml")).unwrap();
    fs::create_dir(here.join("sdk")).unwrap();
    for recipe in [r#"["build", "../shop.yaml", "--out=other"]"#, r#"["mcp", "../shop.yaml"]"#] {
        let mark = format!("{{\"recipe\": {recipe}, \"files\": []}}");
        fs::write(here.join("sdk/.abracadapi"), mark).unwrap();
        assert!(!tool(here, &["update"]).unwrap().status.success());
        assert!(!here.join("other").exists());
    }
}

#[test]
fn diff_reads_the_old_document_from_git() {
    use std::{io::Write, process::Stdio};
    let mut diff = Command::new(env!("CARGO_BIN_EXE_abracadapi"))
        .args(["diff", "-", SHOP])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let old = fs::read_to_string(SHOP).unwrap().replace("items/get", "items/fetch");
    diff.stdin.take().unwrap().write_all(old.as_bytes()).unwrap();
    let said = text(&diff.wait_with_output().unwrap());
    assert!(said.contains("`items.fetch` is now called `items.get`"), "{said}");
}

/// A `stainless.yml` serves as it is, and the names stay when the document changes.
#[test]
fn a_person_chooses_the_names() {
    let folder = tempfile::tempdir().unwrap();
    let here = folder.path();
    let document = fs::read_to_string(SHOP).unwrap();
    fs::write(here.join("shop.yaml"), &document).unwrap();
    fs::write(here.join("new.yaml"), document.replace("created_at", "made_at")).unwrap();
    let names = "organization: { name: shop }
resources:
  $shared: { models: { kind: Kind } }
  products:
    methods:
      findAll: { endpoint: get /items, paginated: false }
      gone: get /nowhere
      hook: { type: webhook_unwrap }
    subresources:
      one: { methods: { read: 'get /items/{another_name}' } }
";
    fs::write(here.join("names.yml"), names).unwrap();
    let words = ["build", "shop.yaml", "--names", "names.yml", "--package", "store", "--out"];
    let output = tool(here, &[&words[..], &["sdk/python"]].concat()).unwrap();
    let said = text(&output);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("GET /nowhere has a name and is not in the document"), "{said}");
    assert!(said.contains("products.hook was left out"), "{said}");

    let changed = ["diff", "shop.yaml", "new.yaml", "--names", "names.yml"];
    assert!(tool(here, &changed).unwrap().status.success());
    // From another folder, because the place of the file is relative to the SDK.
    let output = tool(&here.join("sdk"), &["update", "--from", "../new.yaml"]).unwrap();
    assert!(output.status.success(), "{}", text(&output));
    let sdk = here.join("sdk/python/store");
    let code: String = fs::read_dir(sdk.join("resources"))
        .unwrap()
        .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
        .collect();
    assert!(code.contains("def find_all(") && code.contains("def read("), "{code}");
    let client = fs::read_to_string(sdk.join("client.py")).unwrap();
    assert!(client.contains("products") && client.contains("products_one"), "{client}");
}

#[test]
fn the_check_of_the_answers_stays_after_an_update() {
    let folder = tempfile::tempdir().unwrap();
    let here = folder.path();
    fs::copy(SHOP, here.join("shop.yaml")).unwrap();
    let words = ["build", "shop.yaml", "--out", "sdk", "--check-answers", "--lang"];
    assert!(!tool(here, &[&words[..], &["go"]].concat()).unwrap().status.success());
    assert!(tool(here, &[&words[..], &["typescript"]].concat()).unwrap().status.success());
    let checks = here.join("sdk/src/checks.ts");
    fs::remove_file(&checks).unwrap();
    assert!(tool(here, &["update"]).unwrap().status.success());
    assert!(fs::read_to_string(checks).unwrap().contains("price: \"?number | null\""));
}
