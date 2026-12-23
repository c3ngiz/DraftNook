//! Who gets in, and what happens with requests that no honest agent would send.
#![allow(clippy::unwrap_used)]

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;

use common::with_server;
use draftnook_doc::Document;
use draftnook_editor::Editor;
use draftnook_mcp::{Server, new_token};
use serde_json::json;

const LIST: &[u8] = br#"{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}"#;

#[test]
fn only_the_owner_of_the_token_gets_in() {
    with_server(Editor::new(Document::new()), |client| {
        let status = |name: &str, value: Option<&str>| {
            let mut headers = client.headers();
            headers.retain(|(other, _)| *other != name);
            headers.extend(value.map(|value| (name, value.to_owned())));
            let headers: Vec<_> = headers.iter().map(|(a, b)| (*a, b.clone())).collect();
            client.post(&headers, LIST).status
        };
        assert_eq!(status("Accept-Language", Some("de")), 200);
        assert_eq!(status("Authorization", None), 401);
        let half = "Bearer 01234567";
        for wrong in ["", "Bearer ", "Bearer x", half, common::TOKEN] {
            assert_eq!(status("Authorization", Some(wrong)), 401, "{wrong}");
        }
        // A website in the browser of the user. Its script cannot change these headers.
        assert_eq!(status("Origin", Some("https://example.com")), 403);
        assert_eq!(status("Origin", Some("null")), 403);
        // The same, if the website lets its own name lead to this computer.
        assert_eq!(status("Host", Some("example.com")), 403);
    });
}

#[test]
fn the_status_names_the_file() {
    with_server(Editor::new(Document::new()), |client| {
        let status = client.call("get_status", json!({})).unwrap();
        assert_eq!(status["file"], "Test");
        assert!(client.call("format_disk", json!({})).is_err());
    });
}

#[test]
fn switching_off_ends_connections() {
    let server = Server::start(0, common::TOKEN, || {}).unwrap();
    let address = server.url().replace("http://", "").replace("/mcp", "");
    let mut connection = TcpStream::connect(&address).unwrap();
    // Half a request. The server waits for the rest.
    connection.write_all(b"POST /mcp HTTP/1.1\r\n").unwrap();
    drop(server);
    let mut rest = vec![];
    // The end of the connection is either an empty answer or an error, but no waiting.
    let _ = connection.read_to_end(&mut rest);
    assert_eq!(rest, b"");
    assert!(TcpStream::connect(&address).is_err());
}

#[test]
fn an_empty_token_is_refused() {
    assert!(Server::start(0, "", || {}).is_err());
    let tokens = [new_token().unwrap(), new_token().unwrap()];
    assert_eq!(tokens[0].len(), 64);
    assert_ne!(tokens[0], tokens[1]);
}
