//! Components, variants and variables.
#![allow(clippy::unwrap_used)]

mod common;

use common::{Client, marlow, with_server};
use draftnook_doc::{Document, DocumentKind};
use draftnook_editor::{Command, Editor};
use serde_json::{Value, json};

fn frame(client: &Client, name: &str) -> Value {
    let text = json!({ "kind": "text", "props": { "text": "Label" } });
    let frame = json!({
        "kind": "frame",
        "props": { "name": name, "layout": "row", "gap": 4 },
        "children": [text],
    });
    let created = client.call("create_layers", json!({ "layers": [frame] }));
    created.unwrap()[0]["id"].clone()
}

#[test]
fn a_component_cannot_contain_itself() {
    with_server(Editor::new(Document::new()), |client| {
        let [inner, outer] = ["Inner", "Outer"].map(|name| frame(client, name));
        for id in [&inner, &outer] {
            client
                .call("create_component", json!({ "id": id }))
                .unwrap();
        }
        let again = client.call("create_component", json!({ "id": inner }));
        assert!(again.unwrap_err().contains("only once"));

        let into = |component: &Value, parent: &Value| {
            let new = json!({ "component": component, "parent": parent });
            client.call("create_instance", new)
        };
        let instance = into(&inner, &outer).unwrap();
        assert_eq!(instance[0]["children"][0]["name"], "Label");
        for (component, parent) in [(&outer, &inner), (&inner, &inner)] {
            let error = into(component, parent).unwrap_err();
            assert!(error.contains("cannot contain itself"), "{error}");
        }
    });
}

#[test]
fn an_instance_gets_another_variant() {
    with_server(marlow(), |client| {
        let all = client.call("list_components", json!({})).unwrap();
        let all = all["items"].as_array().unwrap();
        let variants: Vec<_> = all
            .iter()
            .filter(|all| all.get("variant_of").is_some())
            .collect();
        let pair = |component: &Value| -> (String, String) {
            let name = component["name"].as_str().unwrap();
            let (name, value) = name.split(", ").next().unwrap().split_once('=').unwrap();
            (name.to_owned(), value.to_owned())
        };
        let first = variants[0];
        let (name, value) = pair(first);
        let other = variants
            .iter()
            .map(|other| pair(other))
            .find(|(a, b)| *a == name && *b != value);
        let (_, other) = other.unwrap();

        let created = client.call("create_instance", json!({ "component": first["id"] }));
        let id = created.unwrap()[0]["id"].clone();
        let new = json!({ "id": id, "values": { &name: other } });
        client.call("set_variant", new).unwrap();
        let read = client.call("get_layers", json!({ "id": id })).unwrap();
        assert_ne!(read["component"], first["id"]);
        let wrong = json!({ "id": id, "values": { &name: "Nonsense" } });
        let error = client.call("set_variant", wrong).unwrap_err();
        assert!(error.contains(&value), "{error}");
    });
}

#[test]
fn layers_follow_variables() {
    with_server(Editor::new(Document::new()), |client| {
        let theme = |variables: Value| {
            let new = json!({
                "collection": "Theme", "modes": ["Light", "Dark"], "variables": variables,
            });
            client.call("set_variables", new)
        };
        let created = theme(json!([
            { "name": "card", "kind": "color", "values": { "Light": "#FFFFFF", "Dark": "#111111" } },
            { "name": "space", "kind": "number", "values": { "Light": 24 } },
        ]));
        let created = created.unwrap();
        let [card, space] = [0, 1].map(|index| created[index]["id"].clone());
        let id = frame(client, "Card");
        let updates = json!([{ "id": id, "props": { "fill": card } }]);
        client
            .call("update_layers", json!({ "updates": updates }))
            .unwrap();
        let bind = |property: &str, variable: &Value| {
            let new = json!({ "id": id, "property": property, "variable": variable });
            client.call("bind_variable", new)
        };
        let padded = bind("padding", &space).unwrap();
        let read = || client.call("get_layers", json!({ "id": id })).unwrap()["props"].clone();
        assert_eq!(
            read()["padding"],
            json!([24.0, 24.0, 24.0, 24.0]),
            "{padded}"
        );
        assert_eq!(read()["fill"], card);
        theme(json!([{ "name": "space", "values": { "Light": 10 } }])).unwrap();
        assert_eq!(read()["padding"][0], 10.0);
        // Separated, it keeps the value.
        bind("padding", &Value::Null).unwrap();
        theme(json!([{ "name": "space", "values": { "Light": 30 } }])).unwrap();
        assert_eq!(read()["padding"][0], 10.0);

        for (error, reason) in [
            (bind("gap", &card), "kind"),
            (bind("font_size", &space), "does not have it"),
            (bind("width", &space), "fixed first"),
            (theme(json!([{ "name": "new", "values": {} }])), "kind"),
            (
                theme(json!([{ "name": "card", "values": { "Drak": "#000000" } }])),
                "Dark",
            ),
            (
                theme(json!([{ "name": "card", "values": { "Dark": { "alias": card } } }])),
                "variable",
            ),
            (
                theme(json!([{ "name": "space", "values": { "Dark": 1e300 } }])),
                "variable",
            ),
        ] {
            let error = error.unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
    });
}

#[test]
fn frames_and_pages_get_another_mode() {
    with_server(marlow(), |client| {
        let set = |id: &Value, mode: Value| {
            let new = json!({ "id": id, "collection": "Theme", "mode": mode });
            client.call("set_mode", new)
        };
        let page = || client.call("get_layers", json!({ "depth": 1 })).unwrap();
        let find = |name: &str| {
            let page = page();
            let layers = page["children"].as_array().unwrap();
            let found = layers.iter().find(|layer| layer["props"]["name"] == name);
            found.unwrap().clone()
        };
        let screen = find("Home")["id"].clone();
        let picture = || {
            client
                .call("get_screenshot", json!({ "id": screen }))
                .unwrap()
        };
        // The first change of this older file also measures its texts again.
        set(&screen, json!("Light")).unwrap();
        let light = picture();
        set(&screen, json!("Dark")).unwrap();
        assert_eq!(find("Home")["modes"], json!({ "Theme": "Dark" }));
        assert!(picture() != light);
        set(&screen, Value::Null).unwrap();
        assert_eq!(find("Home").get("modes"), None);
        assert!(picture() == light);

        let id = page()["id"].clone();
        set(&id, json!("Dark")).unwrap();
        let pages = client.call("list_pages", json!({})).unwrap();
        assert_eq!(pages[0]["modes"], json!({ "Theme": "Dark" }));
        assert!(picture() != light);

        let error = set(&screen, json!("dark")).unwrap_err();
        assert!(error.contains("Light") && error.contains("Dark"), "{error}");
        let wrong = json!({ "id": screen, "collection": "Themes" });
        let error = client.call("set_mode", wrong).unwrap_err();
        assert!(error.contains("Theme"), "{error}");
    });
}

#[test]
fn pages_are_created_named_and_moved() {
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let first = client.call("list_pages", json!({})).unwrap()[0].clone();
        let dark = client.call("create_page", json!({ "name": "Dark" }));
        let dark = dark.unwrap();
        assert_eq!(dark["is_shown"], false);
        let light = json!({ "name": "Light", "index": 0 });
        client.call("create_page", light).unwrap();
        let update = |new: Value| client.call("update_page", new);
        let new = json!({
            "id": dark["id"], "name": "Night", "index": 0, "background": "#101010",
        });
        let pages = update(new.clone()).unwrap();
        let names = pages.as_array().unwrap().iter().map(|page| &page["name"]);
        let names: Vec<_> = names.collect();
        assert_eq!(names, [&json!("Night"), &json!("Light"), &first["name"]]);
        assert_eq!(pages[0]["background"], "#101010FF");
        assert_eq!(pages[2]["is_shown"], true);
        // Nothing new.
        update(new).unwrap();

        for (wrong, reason) in [
            (json!({ "id": dark["id"], "index": 3 }), "3 pages"),
            (json!({ "id": dark["id"], "name": " " }), "name"),
            (
                json!({ "id": dark["id"], "background": "none" }),
                "needs a color",
            ),
            (json!({ "id": "p99" }), "p99"),
        ] {
            let error = update(wrong).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
    });
    // Three requests have changed something.
    assert_eq!(editor.position(), 3);
    editor.run(Command::Undo);
    assert_eq!(editor.document().pages()[0].name, "Light");
}

#[test]
fn a_deck_has_one_page() {
    let deck = Document::of_kind(DocumentKind::Deck);
    with_server(Editor::new(deck), |client| {
        let error = client.call("create_page", json!({ "name": "Two" }));
        assert!(error.unwrap_err().contains("only one page"));
        let page = client.call("list_pages", json!({})).unwrap()[0]["id"].clone();
        let error = client.call("duplicate_layers", json!({ "ids": [page] }));
        assert!(error.unwrap_err().contains("only one page"));
    });
}

#[test]
fn an_instance_of_a_filling_component_is_as_wide_as_the_component() {
    with_server(Editor::new(Document::new()), |client| {
        let bar = json!({ "kind": "frame", "props": { "width_mode": "fill", "height": 48 } });
        let column = json!({
            "kind": "frame", "props": { "layout": "column", "width": 340 }, "children": [bar],
        });
        let made = client.call("create_layers", json!({ "layers": [column] }));
        let column = made.unwrap()[0].clone();
        let bar = &column["children"][0]["id"];
        client
            .call("create_component", json!({ "id": bar }))
            .unwrap();
        for parent in [Value::Null, column["id"].clone()] {
            let new = json!({ "component": bar, "parent": parent });
            let instance = client.call("create_instance", new).unwrap();
            assert_eq!(instance[0]["box"][2], 340.0);
        }
    });
}
