//! Files that are damaged, or made to do harm. All of them must give an error.

#![allow(clippy::unwrap_used)]

use std::io::{Cursor, Write};

use draftnook_doc::sample;
use draftnook_file::{FileError, read, write};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const MANIFEST: &str = r#"{ "format_version": 1, "app_version": "test" }"#;

/// An archive with this text as its document.
fn archive(document: &[u8]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    let options = SimpleFileOptions::default();
    zip.start_file("manifest.json", options).unwrap();
    zip.write_all(MANIFEST.as_bytes()).unwrap();
    zip.start_file("document.json", options).unwrap();
    zip.write_all(document).unwrap();
    zip.finish().unwrap().into_inner()
}

/// The JSON of a small document with one text replaced.
fn changed(from: &str, to: &str) -> Vec<u8> {
    let json = serde_json::to_string(&sample::cards(5)).unwrap();
    assert!(json.contains(from), "{from} is not in {json}");
    archive(json.replacen(from, to, 1).as_bytes())
}

fn assert_damaged(name: &str, bytes: Vec<u8>) {
    let result = read(Cursor::new(bytes));
    assert!(
        matches!(result, Err(FileError::Damaged(_))),
        "{name}: {result:?}"
    );
}

#[test]
fn a_correct_archive_can_be_read() {
    assert!(read(Cursor::new(changed("Card", "Other"))).is_ok());
}

#[test]
fn damaged_files_are_refused() {
    let mut file = Cursor::new(vec![]);
    write(&sample::cards(5), &mut file).unwrap();
    let complete = file.into_inner();
    for length in [0, 1, 100, complete.len() / 2, complete.len() - 1] {
        assert_damaged("cut off", complete[..length].to_vec());
    }
    // Some bytes do not matter, like the date of an entry. All others must be noticed.
    for index in 0..complete.len() {
        let mut flipped = complete.clone();
        flipped[index] ^= 0xFF;
        match read(Cursor::new(flipped)) {
            Ok(_) | Err(FileError::Damaged(_) | FileError::TooNew) => {}
            other => panic!("byte {index}: {other:?}"),
        }
    }
}

#[test]
fn documents_that_make_no_sense_are_refused() {
    assert_damaged("not JSON", archive(b"{ pages"));
    assert_damaged("other JSON", archive(b"[1, 2]"));
    let children = r#""children":[1,2,3,4,5]"#;
    let cases = [
        ("missing child", children, r#""children":[1,2,3,4,5,6]"#),
        ("lost layer", children, r#""children":[1,2,3,4]"#),
        ("child twice", children, r#""children":[1,2,3,4,4]"#),
        ("wrong parent", r#"{"Page":0}"#, r#"{"Page":7}"#),
        (
            "inside itself",
            r#"{"Page":0},"children":[]"#,
            r#"{"Node":1},"children":[1]"#,
        ),
        ("IDs used up", r#""next_id":6"#, r#""next_id":3"#),
        ("wrong color", "#E4E2DDFF", "#E4E2DDF"),
        ("infinite number", r#""opacity":1.0"#, r#""opacity":1e999"#),
        (
            "too large",
            r#""position":{"x":0.0"#,
            r#""position":{"x":1e300"#,
        ),
        ("wrong number", r#""opacity":1.0"#, r#""opacity":7.0"#),
    ];
    for (name, from, to) in cases {
        assert_damaged(name, changed(from, to));
    }
}

#[test]
fn a_small_file_that_unpacks_to_something_huge_is_refused() {
    let bytes = archive(&vec![b' '; 201_000_000]);
    assert!(bytes.len() < 1_000_000);
    assert_damaged("huge", bytes);
}

#[test]
fn extreme_nesting_is_refused() {
    // Operations refuse this, so it is put together as text.
    let json = serde_json::to_value(sample::cards(5)).unwrap();
    let mut nodes = serde_json::Map::new();
    for id in 0..1_000 {
        let mut node = json["nodes"]["1"].clone();
        if id > 0 {
            node["parent"] = serde_json::json!({ "Node": id - 1 });
        }
        if id < 999 {
            node["children"] = serde_json::json!([id + 1]);
        }
        nodes.insert(id.to_string(), node);
    }
    let mut json = json;
    json["pages"][0]["children"] = serde_json::json!([0]);
    json["nodes"] = nodes.into();
    json["next_id"] = 1_000.into();
    let result = read(Cursor::new(archive(json.to_string().as_bytes())));
    let error = result.unwrap_err().to_string();
    assert!(error.contains("nested"), "{error}");
}
