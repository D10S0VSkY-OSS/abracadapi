//! The folder that `abracadapi skill` writes.

use std::{
    fs,
    io::Result,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn write(document: &str, out: &str, options: &[&str]) -> (PathBuf, Result<Output>) {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(out);
    let _ = fs::remove_dir_all(&out);
    let document = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(document);
    let mut command = Command::new(env!("CARGO_BIN_EXE_abracadapi"));
    let output = command.arg("skill").arg(document).arg("--out").arg(&out).args(options).output();
    (out, output)
}

#[test]
fn it_only_teaches_to_read_unless_told() {
    let (out, output) = write("shop.yaml", "shop-read", &[]);
    assert!(output.unwrap().status.success());
    let guide = fs::read_to_string(out.join("SKILL.md")).unwrap();
    let items = fs::read_to_string(out.join("references/areas/items.md")).unwrap();
    assert!(guide.starts_with("---\nname: shop-read\ndescription: \""));
    assert!(guide.contains("-H \"X-Key: $SHOP_READ_TOKEN\" 'https://eu.shop.test/v1/"));
    assert!(guide.contains("4 operations that create, change or delete were left out"));
    assert!(items.contains("## `GET /items/{id}`") && !items.contains("POST"));

    let (out, output) = write("shop.yaml", "shop-write", &["--allow-write", "--only", "items"]);
    assert!(output.unwrap().status.success());
    let items = fs::read_to_string(out.join("references/areas/items.md")).unwrap();
    assert!(items.contains("- body (multipart, required, `multipart/form-data`)"));
    assert!(fs::read_to_string(out.join("SKILL.md")).unwrap().contains("wait for a yes"));
    assert!(!out.join("references/areas/chat.md").exists());
}

#[test]
fn a_name_or_an_address_that_is_not_valid_is_refused() {
    let (out, output) = write("shop.yaml", "Not Valid", &[]);
    assert!(!output.unwrap().status.success() && !out.exists());
    let options = ["--base-url", "https://x.test/$(touch hacked)"];
    let (out, output) = write("shop.yaml", "shop-address", &options);
    assert!(!output.unwrap().status.success() && !out.exists());
}

#[test]
fn the_document_cannot_write_lines_of_its_own() {
    let options = ["--allow-write", "--base-url", "https://x.test"];
    let (out, output) = write("hostile.yaml", "evil", &options);
    assert!(output.unwrap().status.success());
    let guide = fs::read_to_string(out.join("SKILL.md")).unwrap();
    assert_eq!(guide.lines().filter(|line| *line == "---").count(), 2);
    let command = guide.lines().find(|line| line.starts_with("curl")).unwrap();
    assert_eq!(command, "curl -sS --fail-with-body --max-time 60 'https://x.test/path'");
    let area = fs::read_to_string(out.join("references/areas/evil.md")).unwrap();
    assert!(!area.lines().any(|line| line.starts_with("import os") || line.starts_with("evil()")));
}
