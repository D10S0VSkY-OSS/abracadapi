//! Where `abracadapi build` writes, and where it refuses to.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const SHOP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/shop.yaml");

fn folder(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    path
}

fn build(out: &Path, options: &[&str]) -> std::io::Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_abracadapi"));
    command.args(["build", SHOP, "--out"]).arg(out).args(options).output()
}

#[test]
fn a_folder_with_other_files_is_left_alone() {
    let out = folder("others");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("README.md"), "mine").unwrap();
    let output = build(&out, &[]).unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read_to_string(out.join("README.md")).unwrap(), "mine");
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
}

#[test]
fn writing_again_removes_only_what_it_wrote() {
    let out = folder("again");
    assert!(build(&out, &["--package", "old"]).unwrap().status.success());
    fs::write(out.join("old/mine.py"), "").unwrap();
    assert!(build(&out, &["--package", "new"]).unwrap().status.success());
    assert!(out.join("new/client.py").exists());
    assert!(!out.join("old/client.py").exists());
    assert!(out.join("old/mine.py").exists());
}

#[test]
fn the_list_of_files_cannot_name_others() {
    let out = folder("list");
    let other = folder("list-other");
    fs::create_dir_all(&out).unwrap();
    fs::write(&other, "mine").unwrap();
    let list = serde_json::json!({ "files": ["../list-other", other] });
    fs::write(out.join(".abracadapi"), list.to_string()).unwrap();
    assert!(build(&out, &[]).unwrap().status.success());
    assert!(other.exists());
    fs::remove_file(other).unwrap();
}

#[test]
fn the_same_document_gives_the_same_files() {
    let [one, two] = ["one", "two"].map(folder);
    build(&one, &[]).unwrap();
    build(&two, &[]).unwrap();
    let mark = fs::read_to_string(one.join(".abracadapi")).unwrap();
    assert_eq!(mark, fs::read_to_string(two.join(".abracadapi")).unwrap());
    let mark: serde_json::Value = serde_json::from_str(&mark).unwrap();
    let files = mark["files"].as_array().unwrap();
    assert!(files.len() > 5);
    for name in files.iter().filter_map(serde_json::Value::as_str) {
        assert_eq!(fs::read(one.join(name)).unwrap(), fs::read(two.join(name)).unwrap());
    }
}

#[test]
fn a_package_does_not_take_the_name_of_a_module_of_python() {
    let out = folder("module");
    assert!(build(&out, &["--package", "Platform"]).unwrap().status.success());
    assert!(out.join("platform_api/client.py").exists());
}
