//! Writes a program for the test shop and runs it as a person would.

#[cfg(test)]
mod program;
#[cfg(test)]
mod support;

use std::process::Command;

use program::{run, write};
use support::{Reply, SHOP, shop};

const BANK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/bank.yaml");
const FILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/files.yaml");

#[test]
fn a_command_sends_its_options_and_the_credential() {
    let folder = tempfile::tempdir().unwrap();
    let program = write(SHOP, &folder, "shop", &[]);
    let (url, requests) = shop(vec![Reply::ok("[]")]);
    let words = ["items", "list", "--page", "2", "--kinds", "toy", "--kinds", "food"];
    let words = [&words[..], &["--filter", "{\"min\": 5}", "--base-url", &url]].concat();
    let (is_ok, out, errors) = run(&program, &words, &[("SHOP_TOKEN", "s3cret")]);
    assert!(is_ok, "{errors}");
    assert_eq!(out, "[]\n");
    let request = requests.recv().unwrap();
    let start = "GET /items?page=2&kinds=toy%2Cfood&filter%5Bmin%5D=5 ";
    assert!(request.starts_with(start), "{request}");
    assert!(request.to_lowercase().contains("x-key: s3cret"), "{request}");
}

#[test]
fn writes_are_left_out_unless_allowed() {
    let folder = tempfile::tempdir().unwrap();
    let program = write(SHOP, &folder, "shop", &[]);
    let (is_ok, _, errors) = run(&program, &["items", "delete", "1"], &[]);
    assert!(!is_ok && errors.contains("unrecognized subcommand"), "{errors}");
}

#[test]
fn a_body_comes_from_options_or_whole() {
    let folder = tempfile::tempdir().unwrap();
    let program = write(SHOP, &folder, "shop", &["--allow-write"]);
    let (url, requests) = shop(vec![Reply::ok("{}"), Reply::ok("{}")]);
    let words = ["items", "create", "--kind", "toy", "--price", "1.5", "--base-url", &url];
    assert!(run(&program, &words, &[]).0);
    let request = requests.recv().unwrap();
    assert!(request.ends_with("{\"kind\":\"toy\",\"price\":1.5}"), "{request}");
    let file = folder.path().join("item.json");
    std::fs::write(&file, "{\"kind\": \"food\"}").unwrap();
    let body = format!("@{}", file.display());
    let words = ["items", "create", "--body", &body, "--class", "a", "--base-url", &url];
    assert!(run(&program, &words, &[]).0);
    let request = requests.recv().unwrap();
    assert!(request.ends_with("{\"kind\":\"food\",\"class\":\"a\"}"), "{request}");
}

#[test]
fn a_file_is_uploaded_with_its_name() {
    let folder = tempfile::tempdir().unwrap();
    let program = write(SHOP, &folder, "shop", &["--allow-write"]);
    let (url, requests) = shop(vec![Reply::ok("")]);
    let file = folder.path().join("cat.png");
    std::fs::write(&file, "meow").unwrap();
    let photo = format!("@{}", file.display());
    let words = [
        "items",
        "upload-photo",
        "7",
        "--file",
        &photo,
        "--note",
        "hi",
        "--idempotency-key",
        "k",
        "--base-url",
        &url,
    ];
    let (is_ok, _, errors) = run(&program, &words, &[]);
    assert!(is_ok, "{errors}");
    let request = requests.recv().unwrap();
    assert!(request.starts_with("POST /items/7/photo "), "{request}");
    assert!(request.contains("filename=\"cat.png\"") && request.contains("meow"), "{request}");
}

/// AWS wants the hash of the whole body.
#[test]
fn a_file_for_aws_is_signed() {
    let folder = tempfile::tempdir().unwrap();
    let program = write(FILES, &folder, "files", &["--allow-write"]);
    let (url, requests) = shop(vec![Reply::ok("")]);
    let file = folder.path().join("cat.png");
    std::fs::write(&file, "meow").unwrap();
    let photo = format!("@{}", file.display());
    let words = ["photos", "send", "box", "--file", &photo, "--base-url", &url];
    let (is_ok, _, errors) = run(&program, &words, &[("FILES_TOKEN", "me:key")]);
    assert!(is_ok, "{errors}");
    let request = requests.recv().unwrap();
    assert!(request.contains("AWS4-HMAC-SHA256 Credential=me/"), "{request}");
    assert!(request.contains("filename=\"cat.png\"") && request.contains("meow"), "{request}");
}

#[test]
fn mistakes_and_errors_end_badly() {
    let folder = tempfile::tempdir().unwrap();
    let program = write(SHOP, &folder, "shop", &[]);
    let local = ["--base-url", "http://127.0.0.1:9"];
    let (is_ok, _, errors) =
        run(&program, &[&["items", "list", "--page", "two"], &local[..]].concat(), &[]);
    assert!(!is_ok && errors.contains("not a whole number"), "{errors}");
    let (is_ok, _, errors) = run(&program, &[&["items", "get", "../a"], &local[..]].concat(), &[]);
    assert!(!is_ok && errors.contains("cannot"), "{errors}");
    let secret = [("SHOP_TOKEN", "s3cret")];
    let (is_ok, _, errors) = run(&program, &[&["items", "list"], &local[..]].concat(), &secret);
    assert!(!is_ok && !errors.contains("s3cret"), "{errors}");
}

#[test]
fn a_client_id_is_changed_for_a_token() {
    let folder = tempfile::tempdir().unwrap();
    let program = write(BANK, &folder, "bank", &[]);
    let token = Reply::ok("{\"access_token\":\"t1\",\"expires_in\":60}");
    let (url, requests) = shop(vec![token, Reply::ok("{}")]);
    let variables = [
        ("BANK_CLIENT_ID", "me"),
        ("BANK_CLIENT_SECRET", "s3cret"),
        ("BANK_SCOPES", "read"),
        ("BANK_APP_KEY", "k"),
    ];
    let words = ["accounts", "get-me", "--base-url", &url];
    let words = [&words[..], &["--header", "X-Tenant: a"]].concat();
    let (is_ok, _, errors) = run(&program, &words, &variables);
    assert!(is_ok, "{errors}");
    let asked = requests.recv().unwrap();
    assert!(asked.starts_with("POST /oauth/token "), "{asked}");
    assert!(asked.ends_with("grant_type=client_credentials&scope=read"), "{asked}");
    let call = requests.recv().unwrap();
    assert!(call.starts_with("GET /me?key=k "), "{call}");
    assert!(call.contains("authorization: Bearer t1"), "{call}");
    assert!(call.contains("x-tenant: a"), "{call}");
}

#[test]
fn another_file_is_never_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let out = folder.path().join(if cfg!(windows) { "shop.exe" } else { "shop" });
    std::fs::write(&out, "mine").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_abracadapi"));
    let output = command.args(["cli", SHOP, "--out"]).arg(&out).output().unwrap();
    assert!(!output.status.success());
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "mine");
}

#[test]
fn a_redirect_to_another_host_is_not_followed() {
    let folder = tempfile::tempdir().unwrap();
    let program = write(SHOP, &folder, "shop", &[]);
    let (other, stolen) = shop(vec![Reply::ok("[]")]);
    let (url, _requests) =
        shop(vec![Reply::new(&format!("302 Found\r\nlocation: {other}/items"), "")]);
    let words = ["items", "list", "--base-url", &url];
    let (is_ok, _, errors) = run(&program, &words, &[("SHOP_TOKEN", "s3cret")]);
    assert!(!is_ok && errors.contains("HTTP 302"), "{errors}");
    assert!(stolen.try_recv().is_err());
}
