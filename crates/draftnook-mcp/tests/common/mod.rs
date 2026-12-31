//! The real server with a small client. The client writes its requests by hand, because an
//! attacker would not use a well-behaved library either.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use draftnook_editor::Editor;
use draftnook_mcp::{Design, Server};
use serde_json::{Value, json};

pub const TOKEN: &str = "0123456789abcdef";

pub struct Client {
    pub address: String,
}

pub struct Answer {
    pub status: u16,
    pub body: String,
}

/// Runs the server and does what `test` asks for, like the app does between two frames.
/// Returns the editor as the client has left it.
pub fn with_server(mut editor: Editor, test: impl FnOnce(&Client) + Send) -> Editor {
    let (wake, woken) = mpsc::channel();
    let server = Server::start(0, TOKEN, move || _ = wake.send(())).unwrap();
    let url = server.url();
    let address = url.trim_start_matches("http://").trim_end_matches("/mcp");
    let client = Client {
        address: address.to_owned(),
    };
    thread::scope(|scope| {
        let test = scope.spawn(move || test(&client));
        while !test.is_finished() {
            let _ = woken.recv_timeout(Duration::from_millis(5));
            server.answer(Some(Design::new(&mut editor, "Test")));
        }
        if let Err(panic) = test.join() {
            std::panic::resume_unwind(panic);
        }
    });
    editor
}

/// The example file.
pub fn marlow() -> Editor {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/marlow.dnk");
    Editor::new(draftnook_file::open(path.as_ref()).unwrap())
}

impl Client {
    /// The headers that a real agent sends.
    pub fn headers(&self) -> Vec<(&'static str, String)> {
        vec![
            ("Host", self.address.clone()),
            ("Authorization", format!("Bearer {TOKEN}")),
            ("Content-Type", "application/json".to_owned()),
            ("Accept", "application/json, text/event-stream".to_owned()),
            ("MCP-Protocol-Version", "2025-06-18".to_owned()),
        ]
    }

    pub fn post(&self, headers: &[(&str, String)], body: &[u8]) -> Answer {
        self.post_to("/mcp", headers, body)
    }

    pub fn post_to(&self, path: &str, headers: &[(&str, String)], body: &[u8]) -> Answer {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        let mut head = format!("POST {path} HTTP/1.1\r\nConnection: close\r\n");
        for (name, value) in headers {
            head += &format!("{name}: {value}\r\n");
        }
        head += &format!("Content-Length: {}\r\n\r\n", body.len());
        stream.write_all(head.as_bytes()).unwrap();
        // The server can refuse a large body before it has read everything.
        let _ = stream.write_all(body);
        let mut answer = vec![];
        let _ = stream.read_to_end(&mut answer);
        let answer = String::from_utf8_lossy(&answer);
        let (head, body) = answer.split_once("\r\n\r\n").unwrap_or_default();
        let status = head.split(' ').nth(1).and_then(|code| code.parse().ok());
        Answer {
            status: status.unwrap_or(0),
            body: body.to_owned(),
        }
    }

    /// Calls a tool. An error is what the agent would read.
    pub fn call(&self, tool: &str, arguments: Value) -> Result<Value, String> {
        self.call_at("/mcp", tool, arguments)
    }

    pub fn call_at(&self, path: &str, tool: &str, arguments: Value) -> Result<Value, String> {
        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        });
        let answer = self.post_to(path, &self.headers(), body.to_string().as_bytes());
        assert_eq!(answer.status, 200, "{}", answer.body);
        let answer: Value = serde_json::from_str(&answer.body).unwrap();
        if let Some(error) = answer.get("error") {
            return Err(error["message"].to_string());
        }
        let result = &answer["result"];
        let content = &result["content"][0];
        let Some(text) = content["text"].as_str() else {
            // A picture comes with a text about it.
            let mut content = content.clone();
            let about = result["content"][1]["text"].as_str().unwrap();
            content["about"] = serde_json::from_str(about).unwrap();
            return Ok(content);
        };
        if result["isError"] == true {
            return Err(text.to_owned());
        }
        Ok(serde_json::from_str(text).unwrap())
    }
}

/// What `/mcp/script` answers.
pub struct Reply {
    pub text: String,
    pub pictures: usize,
    pub is_error: bool,
}

impl Reply {
    /// The line with the new IDs.
    fn done(&self) -> &str {
        let mut lines = self.text.lines();
        let done = lines.find(|line| line.starts_with("ok") || line.starts_with("all else ok"));
        let done = done.unwrap_or_else(|| panic!("nothing is done: {}", self.text));
        done.trim_start_matches("all else ")
            .split(';')
            .next()
            .unwrap()
    }

    /// The ID that a script has named with `@name`.
    pub fn key(&self, name: &str) -> String {
        let start = format!("@{name}=");
        let mut words = self.done().split(' ');
        let id = words.find_map(|word| word.strip_prefix(&start));
        id.unwrap_or_else(|| panic!("no @{name}: {}", self.text))
            .to_owned()
    }

    /// The IDs of the new layers, without those from files.
    pub fn made(&self) -> Vec<String> {
        let ids = self
            .done()
            .trim_start_matches("ok")
            .split([',', '@'])
            .next();
        let ranges = ids.unwrap_or_default().split_whitespace();
        let ids = ranges.flat_map(|range| {
            let (first, last) = range.split_once('-').unwrap_or((range, range));
            first.parse::<u64>().unwrap()..=last.parse().unwrap()
        });
        ids.map(|id| id.to_string()).collect()
    }
}

impl Client {
    /// Calls `look` or `edit`.
    pub fn script(&self, tool: &str, arguments: Value) -> Reply {
        let result = self.rpc(
            "/mcp/script",
            "tools/call",
            &json!({ "name": tool, "arguments": arguments }),
        );
        let content = result["content"].as_array().unwrap();
        let texts = content.iter().filter_map(|part| part["text"].as_str());
        Reply {
            text: texts.collect::<Vec<_>>().join("\n"),
            pictures: content
                .iter()
                .filter(|part| part["type"] == "image")
                .count(),
            is_error: result["isError"] == true,
        }
    }

    /// A script without a mistake.
    pub fn edit(&self, script: &str) -> Reply {
        let folder = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/mcp-benchmark/assets"
        );
        let reply = self.script("edit", json!({ "script": script, "dir": folder }));
        assert!(!reply.is_error, "{script}\n{}", reply.text);
        reply
    }

    /// A script with at least one mistake.
    pub fn wrong(&self, script: &str) -> String {
        let reply = self.script("edit", json!({ "script": script }));
        assert!(reply.is_error, "{script}\n{}", reply.text);
        reply.text
    }

    pub fn look(&self, question: &str) -> String {
        let reply = self.script("look", json!({ "q": question }));
        assert!(!reply.is_error, "{question}\n{}", reply.text);
        reply.text
    }

    /// Everything about a layer, from the endpoint with the single tools.
    pub fn layer(&self, id: &str) -> Value {
        let wanted = json!({ "id": id, "depth": 20 });
        self.call("get_layers", wanted).unwrap()
    }

    pub fn rpc(&self, path: &str, method: &str, params: &Value) -> Value {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let answer = self.post_to(path, &self.headers(), body.to_string().as_bytes());
        assert_eq!(answer.status, 200, "{}", answer.body);
        let mut answer: Value = serde_json::from_str(&answer.body).unwrap();
        assert!(answer["error"].is_null(), "{}", answer["error"]);
        answer["result"].take()
    }
}
