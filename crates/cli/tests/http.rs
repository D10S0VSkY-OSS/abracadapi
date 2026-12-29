//! The MCP server over HTTP: who may come in, and that it gives the same as the other one.

#[cfg(test)]
mod support;

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    process::{Child, Command, Stdio},
};

use serde_json::{Value, json};
use support::{Reply, SHOP, shop};

struct Server {
    child: Child,
    address: String,
}

impl Server {
    fn start(api: &str, token: &str) -> std::io::Result<Self> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_abracadapi"));
        command.args(["mcp", SHOP, "--name=shop", "--http=127.0.0.1:0", "--base-url", api]);
        command.env("SHOP_TOKEN", "s3cret").env("SHOP_SERVER_TOKEN", token);
        let mut child = command.stderr(Stdio::piped()).spawn()?;
        let mut line = String::new();
        BufReader::new(child.stderr.take().ok_or(std::io::ErrorKind::Other)?)
            .read_line(&mut line)?;
        let address = line.trim().trim_start_matches("MCP on http://").trim_end_matches("/mcp");
        Ok(Self { child, address: address.to_owned() })
    }

    fn post(&self, headers: &str, body: &Value) -> std::io::Result<String> {
        let body = body.to_string();
        let mut stream = TcpStream::connect(&self.address)?;
        write!(
            stream,
            "POST /mcp HTTP/1.1\r\nconnection: close\r\ncontent-type: application/json\r\n\
             accept: application/json, text/event-stream\r\ncontent-length: {}\r\n{headers}\r\n{body}",
            body.len()
        )?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        Ok(answer)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn call(tool: &str) -> Value {
    let params = json!({ "name": tool, "arguments": {} });
    json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params })
}

const LOCAL: &str = "host: localhost\r\n";

#[test]
fn a_tool_works_without_a_session() {
    let (api, requests) = shop(vec![Reply::ok("[\"a\"]")]);
    let server = Server::start(&api, "").unwrap();
    let answer = server.post(LOCAL, &call("items_list")).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.contains(r#""text":"[\"a\"]""#), "{answer}");
    assert!(requests.recv().unwrap().to_lowercase().contains("x-key: s3cret"));
    let writes = server.post(LOCAL, &call("items_delete")).unwrap();
    assert!(writes.contains("no operation called"), "{writes}");
}

#[test]
fn a_web_page_cannot_call() {
    let server = Server::start("http://127.0.0.1:9", "").unwrap();
    let page = "host: localhost\r\norigin: http://evil.test\r\n";
    // A name of the page that now points at this machine.
    for headers in [page, "host: evil.test\r\n"] {
        let answer = server.post(headers, &call("items_list")).unwrap();
        assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    }
}

#[test]
fn with_a_token_only_who_has_it_comes_in() {
    let server = Server::start("http://127.0.0.1:9", "open sesame").unwrap();
    for wrong in ["", "authorization: Bearer open\r\n", "authorization: Bearer open sesamf\r\n"] {
        let answer = server.post(&format!("{LOCAL}{wrong}"), &call("items_list")).unwrap();
        assert!(answer.starts_with("HTTP/1.1 401"), "{wrong}: {answer}");
    }
    let good = "host: tools.example\r\nauthorization: Bearer open sesame\r\n";
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    assert!(server.post(good, &list).unwrap().contains("items_list"));
}

#[test]
fn other_machines_need_a_token() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_abracadapi"));
    command.args(["mcp", SHOP, "--http=0.0.0.0:0", "--base-url=http://127.0.0.1:9"]);
    let output = command.env_remove("ABRACADAPI_SERVER_TOKEN").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("with a token"));
}
