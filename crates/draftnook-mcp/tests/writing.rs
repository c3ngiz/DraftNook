//! What agents can change, and how a wrong request ends.
#![allow(clippy::unwrap_used)]

mod common;

use common::{Client, marlow, with_server};
use draftnook_doc::Document;
use draftnook_editor::{Command, Editor};
use serde_json::{Value, json};

/// Returns the document before and after the test, and after one undo.
fn undone(editor: Editor, test: impl FnOnce(&Client) + Send) -> [Document; 3] {
    let before = editor.source().clone();
    let mut editor = with_server(editor, test);
    let after = editor.source().clone();
    editor.run(Command::Undo);
    [before, after, editor.source().clone()]
}

fn same_layers(a: &Document, b: &Document) -> bool {
    a.pages() == b.pages() && a.nodes().eq(b.nodes())
}

fn row() -> Value {
    json!({
        "kind": "frame",
        "props": {
            "name": "Row", "layout": "row", "gap": 8, "padding": [10, 20, 10, 20],
            "align_y": "center", "fill": "#FFFFFF", "radius": 12,
        },
        "children": [
            { "kind": "ellipse", "props": { "width": 24, "height": 24, "fill": "#7C3AED80" } },
            { "kind": "text", "props": { "text": "Dark mode", "font_weight": 600 } },
        ],
    })
}

#[test]
fn a_row_is_created_changed_and_undone_in_one_step() {
    let [before, after, undone] = undone(Editor::new(Document::new()), |client| {
        let created = client.call("create_layers", json!({ "layers": [row()] }));
        let created = &created.unwrap()[0];
        assert_eq!(created["children"][1]["name"], "Dark mode");
        // As high as the circle and the padding.
        assert_eq!(created["box"][3], 44.0, "{created}");
        let id = &created["id"];
        let read = client.call("get_layers", json!({ "id": id })).unwrap();
        assert_eq!(read["props"]["layout"], "row");
        assert_eq!(read["props"]["width_mode"], "hug");
        assert_eq!(read["children"][0]["props"]["fill"], "#7C3AED80");
    });
    assert_eq!(after.nodes().count(), 3);
    assert!(same_layers(&before, &undone));
}

#[test]
fn layers_accept_what_was_read() {
    with_server(Editor::new(Document::new()), |client| {
        let layers = client.call("create_layers", json!({ "layers": [row()] }));
        let id = layers.unwrap()[0]["id"].clone();
        let read = || client.call("get_layers", json!({ "id": id })).unwrap();
        let before = read();
        let updates = [&before, &before["children"][0], &before["children"][1]];
        let updates = updates.map(|layer| json!({ "id": layer["id"], "props": layer["props"] }));
        client
            .call("update_layers", json!({ "updates": updates }))
            .unwrap();
        assert_eq!(read(), before);
    });
}

#[test]
fn one_wrong_part_stops_the_whole_request() {
    let [before, after, _] = undone(Editor::new(Document::new()), |client| {
        let bad = [
            (json!({ "width": -5 }), "width"),
            (json!({ "x": 1e300 }), "x, y"),
            (json!({ "fill": "red" }), "fill"),
            (json!({ "fill": "v99" }), "v99"),
            (json!({ "opacity": 7 }), "opacity"),
            (json!({ "gap": 7 }), "gap"),
            (json!({ "font_size": 12 }), "font"),
            (json!({ "name": "x".repeat(1_000_000) }), "name"),
            (json!({ "colour": "#000000" }), "colour"),
        ];
        for (props, reason) in bad {
            let wrong = json!({ "kind": "rectangle", "props": props });
            let error = client.call("create_layers", json!({ "layers": [row(), wrong] }));
            let error = error.unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
            assert!(error.len() < 2000);
        }
        let child = json!({ "kind": "text", "children": [row()] });
        let error = client.call("create_layers", json!({ "layers": [child] }));
        assert!(error.unwrap_err().contains("only frames"));
    });
    assert!(same_layers(&before, &after));
}

#[test]
fn layers_are_moved_and_deleted() {
    with_server(Editor::new(Document::new()), |client| {
        let two = json!({ "layers": [row(), { "kind": "frame", "props": { "x": 300 } }] });
        let created = client.call("create_layers", two).unwrap();
        let [row, frame] = [0, 1].map(|index| created[index]["id"].clone());
        let inner = &created[0]["children"][1]["id"];

        let into_itself = json!({ "ids": [row], "parent": row });
        let error = client.call("move_layers", into_itself).unwrap_err();
        assert!(error.contains("into itself"), "{error}");
        let error = client.call("move_layers", json!({ "ids": [row], "parent": inner }));
        assert!(error.unwrap_err().contains("only frames"));

        client
            .call("move_layers", json!({ "ids": [inner], "parent": frame }))
            .unwrap();
        let moved = client.call("get_layers", json!({ "id": frame })).unwrap();
        assert_eq!(moved["children"][0]["id"], *inner);

        // The text goes with its frame, and is not missing when its turn comes.
        client
            .call("delete_layers", json!({ "ids": [frame, inner] }))
            .unwrap();
        let page = client.call("get_layers", json!({ "depth": 1 })).unwrap();
        assert_eq!(page["children"].as_array().unwrap().len(), 1);
    });
}

#[test]
fn instances_keep_their_structure_but_change_their_look() {
    let [before, after, undone] = undone(marlow(), |client| {
        let page = client.call("get_layers", json!({ "depth": 3 })).unwrap();
        let mut waiting = vec![&page];
        let mut instance = None;
        while let Some(layer) = waiting.pop() {
            let children = layer["children"].as_array();
            let is_text = |child: &&Value| child["kind"] == "text";
            if layer["kind"] == "instance"
                && let Some(text) = children.and_then(|all| all.iter().find(is_text))
            {
                instance = Some((&layer["id"], &text["id"]));
            }
            waiting.extend(children.into_iter().flatten());
        }
        let (instance, text) = instance.unwrap();
        for (tool, arguments) in [
            ("delete_layers", json!({ "ids": [text] })),
            (
                "create_layers",
                json!({ "parent": instance, "layers": [row()] }),
            ),
            (
                "move_layers",
                json!({ "ids": [text], "parent": page["id"] }),
            ),
        ] {
            let error = client.call(tool, arguments).unwrap_err();
            assert!(error.contains("structure"), "{error}");
        }
        let new = json!({ "id": text, "props": { "text": "Agent", "font_size": 13 } });
        client
            .call("update_layers", json!({ "updates": [new] }))
            .unwrap();
        let read = client.call("get_layers", json!({ "id": text })).unwrap();
        assert_eq!(read["props"]["text"], "Agent");
        assert_eq!(read["props"]["font_size"], 13.0);
    });
    assert!(!same_layers(&before, &after));
    assert!(same_layers(&before, &undone));
}

#[test]
fn an_instance_names_what_its_component_decides() {
    let [_, after, undone] = undone(Editor::new(Document::new()), |client| {
        let label = json!({ "kind": "text", "props": { "text": "Label" } });
        let card = json!({
            "kind": "frame",
            "props": { "name": "Card", "layout": "column", "width": 300 },
            "children": [label],
        });
        let card = client.call("create_layers", json!({ "layers": [card] }));
        let card = card.unwrap()[0]["id"].clone();
        client
            .call("create_component", json!({ "id": card }))
            .unwrap();
        let instance = client.call("create_instance", json!({ "component": card }));
        let instance = instance.unwrap()[0].clone();
        let (root, label) = (&instance["id"], &instance["children"][0]["id"]);
        let update = |id: &Value, props: Value| {
            let updates = json!([{ "id": id, "props": props }]);
            client.call("update_layers", json!({ "updates": updates }))
        };
        for (id, props, field) in [
            (root, json!({ "padding": [9, 9, 9, 9] }), "padding"),
            (label, json!({ "width": 150 }), "width"),
            (label, json!({ "width_mode": "fill" }), "width_mode"),
            (label, json!({ "name": "Other" }), "name"),
            // The color alone would work, but the position would get lost.
            (label, json!({ "x": 40, "fill": "#FF0000" }), "x, y"),
        ] {
            let error = update(id, props).unwrap_err();
            let text = format!(
                "comes from the component \"Card\" ({})",
                card.as_str().unwrap()
            );
            assert!(error.contains(field) && error.contains(&text), "{error}");
        }
        let gap = json!({ "collection": "Theme", "variables": [
            { "name": "gap", "kind": "number", "values": { "Mode 1": 8 } },
        ] });
        let gap = client.call("set_variables", gap).unwrap()[0]["id"].clone();
        let bind = json!({ "id": root, "property": "gap", "variable": gap });
        let error = client.call("bind_variable", bind).unwrap_err();
        assert!(error.contains("Card"), "{error}");
        update(root, json!({ "width": 400, "x": 500 })).unwrap();
        update(label, json!({ "text": "Mine", "fill": "#FF0000" })).unwrap();
    });
    assert_ne!(after, undone);
}

#[test]
fn repeating_a_request_makes_no_undo_step() {
    let editor = with_server(marlow(), |client| {
        // Everything that was read, also inside of instances, is no change.
        let page = client.call("get_layers", json!({ "depth": 9 })).unwrap();
        let mut waiting = vec![page["children"].clone()];
        let mut updates = vec![];
        while let Some(layers) = waiting.pop() {
            for layer in layers.as_array().into_iter().flatten() {
                updates.push(json!({ "id": layer["id"], "props": layer["props"] }));
                waiting.push(layer["children"].clone());
            }
        }
        assert!(updates.len() > 100);
        for update in &updates {
            let new = json!({ "updates": [update] });
            let answer = client.call("update_layers", new);
            assert!(answer.is_ok(), "{update}: {answer:?}");
        }
    });
    assert_eq!(editor.position(), 0);
    let new = json!({ "collection": "New", "variables": [
        { "name": "a", "kind": "number", "values": { "Mode 1": 1 } },
    ] });
    let editor = with_server(Editor::new(Document::new()), |client| {
        for _ in 0..3 {
            client.call("set_variables", new.clone()).unwrap();
        }
    });
    assert_eq!(editor.position(), 1);
}
