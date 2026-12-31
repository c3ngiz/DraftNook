//! What agents learn about a design.
#![allow(clippy::unwrap_used)]

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use common::{marlow, with_server};
use draftnook_doc::{Document, sample};
use draftnook_editor::Editor;
use serde_json::{Value, json};

#[test]
fn a_large_page_comes_in_parts() {
    with_server(Editor::new(sample::cards(1000)), |client| {
        let mut skip = 0;
        loop {
            let page = client.call("get_layers", json!({ "skip": skip })).unwrap();
            assert!(page.to_string().len() < 60_000);
            skip += page["children"].as_array().unwrap().len();
            if page.get("next").is_none() {
                break;
            }
        }
        assert_eq!(skip, 1000);
        let pages = client.call("list_pages", json!({})).unwrap();
        assert_eq!(pages[0]["layers"], 1000);
    });
}

#[test]
fn layers_components_and_variables_are_found() {
    with_server(marlow(), |client| {
        let page = client.call("get_layers", json!({ "depth": 1 })).unwrap();
        let first = &page["children"][0];
        assert_eq!(first["kind"], "frame", "{first}");
        assert!(first["child_count"].as_u64().unwrap() > 0);
        let inside = client.call("get_layers", json!({ "id": first["id"] }));
        assert_eq!(inside.unwrap()["props"]["name"], first["props"]["name"]);

        let components = client.call("list_components", json!({})).unwrap();
        let components = components["items"].as_array().unwrap();
        assert!(components.iter().any(|all| all.get("variant_of").is_some()));
        let variables = client.call("list_variables", json!({})).unwrap();
        let color = &variables["items"][0];
        assert_eq!(color["kind"], "color", "{color}");
        assert!(color["values"].as_object().unwrap().len() > 1);

        let error = client.call("get_layers", json!({ "id": "4711" }));
        assert!(error.unwrap_err().contains("no layer \"4711\""));
        let error = client.call("get_layers", json!({ "ID": "1" })).unwrap_err();
        assert!(error.contains("ID"), "{error}");
        assert_eq!(
            client.call("get_selection", json!({})).unwrap()["items"],
            json!([])
        );
    });
}

#[test]
fn screenshots_have_a_limited_size() {
    with_server(marlow(), |client| {
        let width = |arguments| {
            let picture = client.call("get_screenshot", arguments)?;
            assert_eq!(picture["mimeType"], "image/png");
            let png = STANDARD.decode(picture["data"].as_str().unwrap()).unwrap();
            // A PNG starts with its size, after 16 other bytes.
            let bytes = png[16..20].try_into().unwrap();
            Ok::<_, String>(u32::from_be_bytes(bytes))
        };
        let page = client.call("get_layers", json!({})).unwrap();
        let screen = &page["children"][0]["id"];
        assert_eq!(width(json!({ "id": screen })), Ok(390));
        assert_eq!(width(json!({ "id": screen, "scale": 2 })), Ok(780));
        let widest = width(json!({ "scale": 1e308 })).unwrap();
        assert!((1900..=2000).contains(&widest), "{widest}");
        assert!(width(json!({ "scale": -1 })).unwrap_err().contains("scale"));
        assert!(width(json!({ "id": "4711" })).unwrap_err().contains("4711"));
    });
}

#[test]
fn a_large_board_is_seen_in_parts() {
    with_server(Editor::new(Document::new()), |client| {
        let layer = |x, y, width, height, fill| {
            let props = json!({ "x": x, "y": y, "width": width, "height": height, "fill": fill });
            json!({ "kind": "rectangle", "props": props })
        };
        let board = json!({
            "kind": "frame",
            "props": { "x": 100, "y": 200, "width": 3440, "height": 17632 },
            "children": [layer(1000, 9000, 50, 40, "#FF0000")],
        });
        let board = client.call("create_layers", json!({ "layers": [board] }));
        let id = board.unwrap()[0]["id"].clone();
        let see = |new: Value| client.call("get_screenshot", new);
        let all = see(json!({ "id": id })).unwrap()["about"].clone();
        assert_eq!(all["scale"], 0.09);
        let largest = see(json!({ "id": id, "scale": 1 })).unwrap();
        assert_eq!(largest["about"]["scale"], 0.11);
        assert_eq!(all["whole"], json!([0.0, 0.0, 3440.0, 17632.0]));
        // In the coordinates of the layers inside, and for the page in those of the page.
        let part = see(json!({ "id": id, "area": [1000, 9000, 50, 40], "scale": 2 }));
        let part = part.unwrap();
        assert_eq!(part["about"]["scale"], 2.0);
        assert_eq!(part["about"]["area"], json!([1000.0, 9000.0, 50.0, 40.0]));
        let same = see(json!({ "area": [1100, 9200, 50, 40], "scale": 2 }));
        assert!(part["data"] == same.unwrap()["data"]);
        // Only what exists.
        let edge = see(json!({ "id": id, "area": [3400, 0, 500, 100] })).unwrap();
        assert_eq!(edge["about"]["area"], json!([3400.0, 0.0, 40.0, 100.0]));
        for area in [
            [5000.0, 0.0, 10.0, 10.0],
            [0.0, 0.0, -5.0, 10.0],
            [0.0, 0.0, 1e308, 0.0],
        ] {
            let error = see(json!({ "id": id, "area": area })).unwrap_err();
            assert!(error.contains("17632"), "{error}");
        }
    });
}

#[test]
fn a_page_is_seen_in_front_of_its_background() {
    with_server(Editor::new(sample::cards(12)), |client| {
        let see = || client.call("get_screenshot", json!({})).unwrap()["data"].clone();
        let before = see();
        let page = client.call("list_pages", json!({})).unwrap()[0]["id"].clone();
        let dark = json!({ "id": page, "background": "#000000" });
        client.call("update_page", dark).unwrap();
        assert!(see() != before);
    });
}

#[test]
fn every_frame_tells_whether_it_clips() {
    with_server(Editor::new(Document::new()), |client| {
        let layers = json!([
            { "kind": "frame" },
            { "kind": "frame", "props": { "clip": false } },
            { "kind": "text" },
        ]);
        client
            .call("create_layers", json!({ "layers": layers }))
            .unwrap();
        let page = client.call("get_layers", json!({})).unwrap();
        let clip = [0, 1, 2].map(|index| page["children"][index]["props"]["clip"].clone());
        assert_eq!(clip, [json!(true), json!(false), Value::Null]);
    });
}

#[test]
fn layers_are_found_by_kind_and_parent() {
    with_server(Editor::new(Document::new()), |client| {
        let layers = json!([
            {
                "kind": "frame",
                "props": { "name": "Screen A" },
                "children": [
                    { "kind": "text", "props": { "text": "Title A" } },
                    { "kind": "rectangle", "props": { "name": "Card A" } },
                ],
            },
            {
                "kind": "frame",
                "props": { "name": "Screen B" },
                "children": [
                    { "kind": "text", "props": { "text": "Title B" } },
                ],
            },
        ]);
        let made = client
            .call("create_layers", json!({ "layers": layers }))
            .unwrap();
        let screen_a = &made[0]["id"];

        let all_texts = client
            .call("find_layers", json!({ "kind": "text" }))
            .unwrap();
        assert_eq!(all_texts["items"].as_array().unwrap().len(), 2);

        let texts_in_a = client
            .call("find_layers", json!({ "kind": "text", "parent": screen_a }))
            .unwrap();
        let items = texts_in_a["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["text"], "Title A");

        let all_in_a = client
            .call("find_layers", json!({ "parent": screen_a }))
            .unwrap();
        assert_eq!(all_in_a["items"].as_array().unwrap().len(), 2);
    });
}
