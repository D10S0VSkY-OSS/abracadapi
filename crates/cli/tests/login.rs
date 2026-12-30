//! The login of a person with a browser, which here is a plain call to the address that it gives.

#[cfg(test)]
mod support;

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::Path,
    process::{Command, Stdio},
};

use serde_json::json;
use support::{Reply, SHOP, shop};

fn program(home: &Path, words: &[&str]) -> Command {
    of(Path::new(env!("CARGO_BIN_EXE_abracadapi")), home, words)
}

fn of(file: &Path, home: &Path, words: &[&str]) -> Command {
    let mut command = Command::new(file);
    command.args(words).current_dir(home).env_remove("CLUB_TOKEN");
    for folder in ["HOME", "XDG_CONFIG_HOME", "APPDATA"] {
        command.env(folder, home);
    }
    command.env("CLUB_CLIENT_ID", "me").stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

/// An API with both flows, whose server also gives the tokens.
fn document(home: &Path, url: &str) -> std::io::Result<()> {
    let flows = json!({
        "authorizationCode": {
            "authorizationUrl": format!("{url}/authorize?theme=dark"),
            "tokenUrl": format!("{url}/token"), "scopes": { "read": "Read" },
        },
        "clientCredentials": { "tokenUrl": format!("{url}/token"), "scopes": {} },
    });
    let document = json!({
        "openapi": "3.0.3", "info": { "title": "Club", "version": "1" },
        "servers": [{ "url": url }],
        "components": { "securitySchemes": { "login": { "type": "oauth2", "flows": flows } } },
        "paths": { "/people": { "get": { "operationId": "people_list" } } },
    });
    fs::write(home.join("club.json"), document.to_string())
}

fn visit(port: &str, path: &str) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(format!("127.0.0.1:{port}"))?;
    write!(stream, "GET {path} HTTP/1.1\r\nhost: x\r\n\r\n")?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    Ok(answer)
}

/// The value of a pair in the address of the page.
fn value<'a>(page: &'a str, name: &str) -> &'a str {
    let mut pairs = page.split(['?', '&']).filter_map(|pair| pair.split_once('='));
    pairs.find(|(key, _)| *key == name).map(|(_, value)| value).unwrap_or_default()
}

fn token(token: &str, life: u32) -> Reply {
    let answer = json!({ "access_token": token, "refresh_token": "again", "expires_in": life });
    Reply::ok(&answer.to_string())
}

#[test]
fn a_person_logs_in_and_the_token_is_renewed() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path();
    // The first token ends at once, so the first call asks for another.
    let (url, requests) =
        shop(vec![token("one", 1), token("two", 3600), Reply::ok("[1]"), Reply::ok("[2]")]);
    document(home, &url).unwrap();

    let words = ["login", "club.json", "--name=club", "--no-browser", "--scopes=read"];
    let mut child = program(home, &words).spawn().unwrap();
    let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
    let page = lines.find_map(|line| line.ok().filter(|line| line.starts_with("http"))).unwrap();
    assert!(page.starts_with(&format!("{url}/authorize?theme=dark&response_type=code&")), "{page}");
    assert_eq!((value(&page, "scope"), value(&page, "client_id")), ("read", "me"));
    let (_, port) = value(&page, "redirect_uri").rsplit_once("%3A").unwrap();
    let port = port.trim_end_matches("%2Fcallback");
    // A page that guesses the port does not know the state.
    let stolen = visit(port, "/callback?code=evil&state=guess").unwrap();
    assert!(stolen.starts_with("HTTP/1.1 404"), "{stolen}");
    let good = format!("/callback?code=yes&state={}", value(&page, "state"));
    assert!(visit(port, &good).unwrap().contains("You can close this page"));
    assert!(child.wait().unwrap().success());
    let asked = requests.recv().unwrap();
    assert!(asked.contains("code=yes&") && asked.contains("&code_verifier="), "{asked}");

    let file = home.join("abracadapi/club.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert!(program(home, &["cli", "club.json", "--out=bin/club"]).status().unwrap().success());
    let club = home.join(format!("bin/club{}", std::env::consts::EXE_SUFFIX));
    let run = |words: &[&str]| of(&club, home, words).output().unwrap();
    for answer in ["[1]", "[2]"] {
        let output = run(&["people", "list"]);
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), answer, "{output:?}");
    }
    assert!(requests.recv().unwrap().contains("grant_type=refresh_token&refresh_token=again"));
    for _ in 0..2 {
        assert!(requests.recv().unwrap().contains("Bearer two"));
    }
    // The token is only for the API of the login.
    let other = run(&["people", "list", "--base-url", "http://127.0.0.1:9"]);
    assert!(String::from_utf8_lossy(&other.stderr).contains("the login is for"), "{other:?}");
    assert!(run(&["login", "--help"]).status.success());
    assert!(run(&["logout"]).status.success() && !file.exists());
}

#[test]
fn the_places_may_be_in_another_document() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path();
    let found = json!({ "authorization_endpoint": "/yes", "token_endpoint": "/token" });
    let (url, requests) = shop(vec![Reply::ok(&found.to_string()), token("one", 3600)]);
    let scheme = json!({ "type": "openIdConnect", "openIdConnectUrl": "/known" });
    let document = json!({
        "openapi": "3.1.0", "info": { "title": "Club", "version": "1" },
        "servers": [{ "url": url }], "components": { "securitySchemes": { "id": scheme } },
        "paths": { "/people": { "get": {} } },
    });
    fs::write(home.join("club.json"), document.to_string()).unwrap();
    let words = ["login", "club.json", "--name=club", "--no-browser"];
    let mut child = program(home, &words).spawn().unwrap();
    let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
    let page = lines.find_map(|line| line.ok().filter(|line| line.starts_with("http"))).unwrap();
    assert!(page.starts_with(&format!("{url}/yes?")), "{page}");
    assert_eq!(value(&page, "scope"), "openid");
    let (_, port) = value(&page, "redirect_uri").rsplit_once("%3A").unwrap();
    let good = format!("/callback?code=yes&state={}", value(&page, "state"));
    visit(port.trim_end_matches("%2Fcallback"), &good).unwrap();
    assert!(child.wait().unwrap().success());
    assert!(requests.recv().unwrap().starts_with("GET /known"));
}

#[test]
fn a_login_is_not_done_in_the_clear() {
    let folder = tempfile::tempdir().unwrap();
    document(folder.path(), "http://api.test").unwrap();
    let words = ["login", "club.json", "--name=club", "--no-browser"];
    let output = program(folder.path(), &words).output().unwrap();
    assert!(String::from_utf8_lossy(&output.stderr).contains("only done over https"));
}

#[test]
fn without_an_identifier_it_says_what_is_missing() {
    let folder = tempfile::tempdir().unwrap();
    document(folder.path(), "https://api.test").unwrap();
    let words = ["login", "club.json", "--name=club"];
    let output = program(folder.path(), &words).env_remove("CLUB_CLIENT_ID").output().unwrap();
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        text.contains("CLUB_CLIENT_ID") && text.contains("scopes that it knows: read"),
        "{text}"
    );
}

#[test]
fn an_api_without_a_login_says_so() {
    let folder = tempfile::tempdir().unwrap();
    let output = program(folder.path(), &["login", SHOP, "--base-url=https://a.test"]).output();
    let text = String::from_utf8_lossy(&output.unwrap().stderr).into_owned();
    assert!(text.contains("has no login with a browser"), "{text}");
}
