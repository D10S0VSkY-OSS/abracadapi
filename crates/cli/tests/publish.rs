//! `--publish github`: the workflow, and what each registry asks of a package.

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const SHOP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/shop.yaml");
const PUBLISH: [&str; 4] = ["--publish", "github", "--repository", "acme/shop"];

fn tool(folder: &Path, words: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_abracadapi")).args(words).current_dir(folder).output()
}

fn start() -> std::io::Result<tempfile::TempDir> {
    let folder = tempfile::tempdir()?;
    fs::create_dir(folder.path().join(".git"))?;
    fs::copy(SHOP, folder.path().join("shop.yaml"))?;
    Ok(folder)
}

fn build(here: &Path, lang: &str, more: &[&str]) -> std::io::Result<Output> {
    let out = format!("sdk/{lang}");
    let words = [&["build", "shop.yaml", "--lang", lang, "--out", &out], &PUBLISH[..], more];
    tool(here, &words.concat())
}

#[test]
fn every_language_gets_its_workflow_and_its_data() {
    let folder = start().unwrap();
    let here = folder.path();
    for (lang, file, texts) in [
        ("python", "pyproject.toml", ["license = \"MIT\"", "https://github.com/acme/shop"]),
        ("typescript", "package.json", ["\"MIT\"", "\"directory\": \"sdk/typescript\""]),
        ("rust", "Cargo.toml", ["license = \"MIT\"", "https://github.com/acme/shop"]),
        ("go", "go.mod", ["module github.com/acme/shop/sdk/go\n", "go 1"]),
    ] {
        let output = build(here, lang, &["--license", "MIT"]).unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let read = |path: String| fs::read_to_string(here.join(path)).unwrap();
        let data = read(format!("sdk/{lang}/{file}"));
        assert!(texts.iter().all(|text| data.contains(text)), "{data}");
        assert!(read(format!("sdk/{lang}/.abracadapi")).contains("\"version\": \"1.0.0\""));
        let workflow = read(format!(".github/workflows/publish-sdk-{lang}.yml"));
        assert!(!workflow.replace("${{", "").replace("%{", "").contains('{'), "{workflow}");
    }
}

#[test]
fn update_keeps_publishing_and_go_takes_its_second_version() {
    let folder = start().unwrap();
    let here = folder.path();
    assert!(build(here, "go", &[]).unwrap().status.success());
    let document = fs::read_to_string(SHOP).unwrap().replace("created_at", "made_at");
    fs::write(here.join("new.yaml"), document).unwrap();
    let path = here.join(".github/workflows/publish-sdk-go.yml");
    let before = fs::read_to_string(&path).unwrap();
    assert!(tool(here, &["update", "--from", "new.yaml"]).unwrap().status.success());
    let module = fs::read_to_string(here.join("sdk/go/go.mod")).unwrap();
    assert!(module.starts_with("module github.com/acme/shop/sdk/go/v2\n"), "{module}");
    // The token of an action cannot change workflows, so a new version must not.
    assert_eq!(before, fs::read_to_string(&path).unwrap());
}

#[test]
fn what_cannot_be_published_is_refused() {
    let folder = start().unwrap();
    let here = folder.path();
    assert!(!build(here, "rust", &[]).unwrap().status.success(), "crates.io needs a licence");
    assert!(!build(here, "python", &["--license", "MIT\"\nx = 1"]).unwrap().status.success());
    let bad =
        ["build", "shop.yaml", "--out", "a", "--publish", "github", "--repository", "a/${{x}}"];
    assert!(!tool(here, &bad).unwrap().status.success());
    let odd = [&["build", "shop.yaml", "--out", "a b"], &PUBLISH[..]].concat();
    assert!(!tool(here, &odd).unwrap().status.success());
    let mine = here.join(".github/workflows/publish-sdk-python.yml");
    fs::create_dir_all(mine.parent().unwrap()).unwrap();
    fs::write(&mine, "mine").unwrap();
    assert!(!build(here, "python", &[]).unwrap().status.success());
    assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");
}
