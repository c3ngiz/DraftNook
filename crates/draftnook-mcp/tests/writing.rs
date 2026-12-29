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
fn ids_only_follows_the_tree_through_the_requested_depth() {
    let layers = json!([
        { "kind": "frame", "children": [row(), { "kind": "star" }] },
        { "kind": "line" }
    ]);
    let create = |mut request: Value| {
        request["layers"] = layers.clone();
        let mut reply = Value::Null;
        let editor = with_server(Editor::new(Document::new()), |client| {
            reply = client
                .call("create_layers", request)
                .expect("create layers");
        });
        (reply, editor)
    };
    let (full, original) = create(json!({}));
    assert!(full[0]["box"].is_array());
    assert_eq!(create(json!({ "ids_only": false })).0, full);
    let frame = &full[0]["id"];
    let line = &full[1]["id"];
    let row = &full[0]["children"][0];
    let star = &full[0]["children"][1]["id"];
    let circle = &row["children"][0]["id"];
    let text = &row["children"][1]["id"];
    for (depth, expected) in [
        (Some(0), json!([frame, line])),
        (Some(1), json!([frame, row["id"], star, line])),
        (None, json!([frame, row["id"], circle, text, star, line])),
    ] {
        let mut request = json!({ "ids_only": true });
        if let Some(depth) = depth {
            request["depth"] = depth.into();
        }
        let (reply, editor) = create(request);
        assert_eq!(reply, json!({ "ids": expected }));
        assert_eq!(editor.source(), original.source());
    }
}

#[test]
fn ids_only_keeps_font_warnings_for_returned_layers() {
    with_server(Editor::new(Document::new()), |client| {
        let mut layer = row();
        layer["children"][1]["props"]["font"] = "Nonsense Sans".into();
        let mut request = json!({ "layers": [layer], "ids_only": true });
        let reply = client
            .call("create_layers", request.clone())
            .expect("create row");
        let text = reply["ids"][2].as_str().expect("text ID");
        let warning = reply["warnings"][text]
            .as_str()
            .expect("missing font warning");
        assert!(warning.contains("Nonsense Sans"), "{warning}");
        request["depth"] = 0.into();
        let root = client.call("create_layers", request).expect("create row");
        assert!(root.get("warnings").is_none());
    });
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
fn a_deleted_component_is_gone_but_its_instance_stays() {
    with_server(Editor::new(Document::new()), |client| {
        let made = client.call("create_layers", json!({ "layers": [row()] }));
        let made = &made.unwrap()[0];
        let (id, inner) = (&made["id"], &made["children"][1]["id"]);
        client
            .call("create_component", json!({ "id": id }))
            .unwrap();
        let instance = client.call("create_instance", json!({ "component": id }));
        let instance = &instance.unwrap()[0]["id"];

        let deleted = client
            .call("delete_layers", json!({ "ids": [id] }))
            .unwrap();
        assert_eq!(deleted, json!([{ "id": id, "is_deleted": true }]));
        for id in [id, inner] {
            let error = client.call("get_layers", json!({ "id": id })).unwrap_err();
            assert!(error.contains("no layer"), "{error}");
        }
        let read = client
            .call("get_layers", json!({ "id": instance }))
            .unwrap();
        assert_eq!(read["children"][1]["props"]["text"], "Dark mode");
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
            (
                root,
                json!({ "padding": [9, 9, 9, 9], "align_x": "end" }),
                "align_x",
            ),
            (root, json!({ "layout": "row" }), "layout"),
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
        client.call("bind_variable", bind).unwrap();
        let read = |id: &Value| {
            let read = client.call("get_layers", json!({ "id": id })).unwrap();
            read["props"].clone()
        };
        assert_eq!(read(root)["gap"], 8.0);
        update(
            root,
            json!({ "width": 400, "x": 500, "padding": [9, 20, 9, 20] }),
        )
        .unwrap();
        update(
            label,
            json!({ "text": "Mine", "fill": "#FF0000", "width": 150 }),
        )
        .unwrap();
        assert_eq!(read(label)["width"], 150.0);
        update(label, json!({ "width_mode": "fill" })).unwrap();
        assert_eq!(read(label)["width"], 360.0);
        // Everything else still follows the component.
        update(&card, json!({ "fill": "#00FF00", "padding": [1, 1, 1, 1] })).unwrap();
        let read = read(root);
        assert_eq!(read["fill"], "#00FF00FF");
        assert_eq!(read["padding"], json!([9.0, 20.0, 9.0, 20.0]));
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

#[test]
fn a_screen_is_duplicated_and_undone_in_one_step() {
    let [before, after, undone] = undone(marlow(), |client| {
        let page = client.call("get_layers", json!({ "depth": 1 })).unwrap();
        let children = page["children"].as_array().unwrap();
        let home = children
            .iter()
            .find(|layer| layer["props"]["name"] == "Home")
            .unwrap();
        let new = json!({ "ids": [home["id"]], "x": 1200, "y": 50 });
        let copy = client.call("duplicate_layers", new).unwrap()[0].clone();
        assert_eq!(copy["from"], home["id"]);
        assert_eq!(
            copy["box"][0],
            home["props"]["x"].as_f64().unwrap() + 1200.0
        );
        assert_eq!(copy["box"][1], home["props"]["y"].as_f64().unwrap() + 50.0);
        // The IDs lead to the same layers.
        let inside = copy["inside"].as_object().unwrap();
        assert!(inside.len() > 5);
        for (from, to) in inside {
            let read = |id: &str| {
                let arguments = json!({ "id": id, "depth": 0 });
                client.call("get_layers", arguments).unwrap()
            };
            let [mut from, mut to] = [read(from), read(to.as_str().unwrap())];
            for layer in [&mut from, &mut to] {
                layer.as_object_mut().unwrap().remove("id");
            }
            assert_eq!(from["props"], to["props"]);
        }
        let picture = |id: &Value| client.call("get_screenshot", json!({ "id": id })).unwrap();
        assert!(picture(&home["id"]) == picture(&copy["id"]));
    });
    assert!(!same_layers(&before, &after));
    assert!(same_layers(&before, &undone));
}

#[test]
fn copies_go_to_other_parents_and_pages() {
    let editor = with_server(Editor::new(Document::new()), |client| {
        let made = client.call("create_layers", json!({ "layers": [row(), row()] }));
        let made = made.unwrap();
        let [first, second] = [0, 1].map(|index| made[index]["id"].clone());
        let inner = &made[0]["children"][0]["id"];
        // The circle inside goes with its row.
        let new = json!({ "ids": [first, inner], "parent": second });
        let copy = client.call("duplicate_layers", new).unwrap();
        assert_eq!(copy.as_array().unwrap().len(), 1);
        let read = client.call("get_layers", json!({ "id": second })).unwrap();
        assert_eq!(read["children"][2]["id"], copy[0]["id"]);

        client
            .call("create_component", json!({ "id": first }))
            .unwrap();
        let copy = client.call("duplicate_layers", json!({ "ids": [first] }));
        let copy = copy.unwrap();
        assert_eq!(copy[0]["inside"], json!({}));
        let read = client.call("get_layers", json!({ "id": copy[0]["id"] }));
        assert_eq!(read.unwrap()["component"], first);

        let page = client.call("list_pages", json!({})).unwrap()[0].clone();
        let copy = client.call("duplicate_layers", json!({ "ids": [page["id"]] }));
        let copy = copy.unwrap()[0].clone();
        assert_eq!(
            copy["name"],
            format!("{} copy", page["name"].as_str().unwrap())
        );
        assert_eq!(copy["layers"], page["layers"]);
        // The user stays where they are.
        assert_eq!(copy["is_shown"], false);
        let wrong = json!({ "ids": [page["id"]], "x": 10 });
        let error = client.call("duplicate_layers", wrong).unwrap_err();
        assert!(error.contains("not for a page"), "{error}");
        let far = json!({ "ids": [first], "x": 1e300 });
        assert!(client.call("duplicate_layers", far).is_err());
    });
    assert_eq!(editor.document().pages().len(), 2);
}

#[test]
fn failed_updates_can_be_skipped() {
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let made = client.call("create_layers", json!({ "layers": [row()] }));
        let made = made.unwrap()[0].clone();
        let [circle, text] = [0, 1].map(|index| &made["children"][index]["id"]);
        let updates = json!([
            { "id": circle, "props": { "fill": "#FF0000" } },
            { "id": text, "props": { "radius": 4 } },
            { "id": "4711", "props": { "x": 4 } },
            { "id": text, "props": { "text": "New" } },
        ]);
        let update = |updates: &Value, skips: bool| {
            let new = json!({ "updates": updates, "skip_failed": skips });
            client.call("update_layers", new)
        };
        assert!(update(&updates, false).unwrap_err().contains("radius"));
        let answer = update(&updates, true).unwrap();
        assert_eq!(answer["changed"].as_array().unwrap().len(), 2);
        assert_eq!(answer["failed"][0]["id"], *text);
        let error = answer["failed"][0]["error"].as_str().unwrap();
        assert!(
            error.contains("radius") && error.contains("Dark mode"),
            "{error}"
        );
        assert_eq!(answer["failed"][1]["id"], "4711");
        let error = update(&json!([updates[1], updates[2]]), true).unwrap_err();
        assert!(error.contains("All 2 failed"), "{error}");

        // The second one would take back the first one.
        let twice = json!([
            { "id": circle, "props": { "width": 30 } },
            { "id": circle, "props": { "height": 30 } },
        ]);
        let error = update(&twice, false).unwrap_err();
        assert!(error.contains("listed twice"), "{error}");
    });
    assert_eq!(editor.position(), 2);
    editor.run(Command::Undo);
    // Both changes were one step.
    let texts = editor
        .document()
        .nodes()
        .filter_map(|(id, _)| editor.text(id));
    let texts: Vec<_> = texts.map(|content| content.text.as_str()).collect();
    assert_eq!(texts, ["Dark mode"]);
}

#[test]
fn an_agent_only_undoes_its_own_changes() {
    let create = |client: &Client| {
        client
            .call("create_layers", json!({ "layers": [row()] }))
            .unwrap();
    };
    let undo = |client: &Client| client.call("undo", json!({}));
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        assert!(undo(client).unwrap_err().contains("not from an agent"));
        create(client);
        create(client);
        undo(client).unwrap();
        create(client);
        // Both, one after the other.
        undo(client).unwrap();
        undo(client).unwrap();
        assert!(undo(client).is_err());
        create(client);
    });
    assert_eq!(editor.document().nodes().count(), 3);
    let row = editor.document().pages()[0].children[0];
    editor.select(row);
    editor.run(Command::Duplicate);
    let mut editor = with_server(editor, |client| {
        assert!(undo(client).unwrap_err().contains("user"));
        create(client);
        undo(client).unwrap();
        assert!(undo(client).is_err());
    });
    assert_eq!(editor.document().nodes().count(), 6);
    // Without the step of the user, that of the agent is the last one again.
    editor.run(Command::Undo);
    let editor = with_server(editor, |client| assert!(undo(client).is_ok()));
    assert_eq!(editor.document().nodes().count(), 0);
}

/// Creates a layer, checks what is read, and that sending it back changes nothing.
fn read_back(client: &Client, kind: &str, props: Value) -> Value {
    let layer = json!({ "kind": kind, "props": props });
    let made = client.call("create_layers", json!({ "layers": [layer] }));
    let id = made.unwrap()[0]["id"].clone();
    let read = client.call("get_layers", json!({ "id": id })).unwrap();
    for (name, value) in props.as_object().unwrap() {
        assert_eq!(read["props"][name], *value, "{name}");
    }
    // Also as a new layer, which has none of it yet.
    let copy = json!({ "kind": kind, "props": read["props"] });
    let copy = client.call("create_layers", json!({ "layers": [copy] }));
    let copy = copy.unwrap()[0]["id"].clone();
    let copy = client.call("get_layers", json!({ "id": copy })).unwrap();
    assert_eq!(copy["props"], read["props"]);
    id
}

fn set(client: &Client, id: &Value, props: Value) -> Result<Value, String> {
    let updates = json!([{ "id": id, "props": props }]);
    client.call("update_layers", json!({ "updates": updates }))?;
    Ok(client.call("get_layers", json!({ "id": id })).unwrap()["props"].clone())
}

#[test]
fn corners_and_strokes_have_details() {
    with_server(Editor::new(Document::new()), |client| {
        let sheet = json!({ "radius": [24.0, 24.0, 0.0, 0.0] });
        read_back(client, "frame", sheet);
        let line = json!({ "stroke": "#DDDDDDFF", "stroke_width": [0.0, 0.0, 1.0, 0.0] });
        read_back(client, "frame", line);
        let drop = json!({
            "stroke": "#0000FFFF", "stroke_width": 2.0, "stroke_position": "center",
            "stroke_dashes": [6.0, 4.0], "radius": 8.0,
        });
        let id = read_back(client, "rectangle", drop);
        // Another color keeps the rest.
        let read = set(client, &id, json!({ "stroke": "#FF0000" })).unwrap();
        assert_eq!(read["stroke_dashes"], json!([6.0, 4.0]));
        assert_eq!(read["stroke_position"], "center");
        let read = set(client, &id, json!({ "stroke_dashes": [], "radius": 0 })).unwrap();
        assert!(read.get("stroke_dashes").is_none() && read.get("radius").is_none());

        let ellipse = read_back(client, "ellipse", json!({ "stroke": "#0000FFFF" }));
        for (id, props, reason) in [
            (
                &ellipse,
                json!({ "stroke_width": [1, 0, 0, 0] }),
                "four sides",
            ),
            (&id, json!({ "stroke_dashes": [1] }), "two numbers"),
            (&id, json!({ "stroke_dashes": [0, 0] }), "stroke_dashes"),
            (
                &id,
                json!({ "stroke_width": [1, 1, 1, -1] }),
                "stroke_width",
            ),
            (&id, json!({ "radius": [1, 2] }), "four numbers"),
        ] {
            let error = set(client, id, props).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
    });
}

#[test]
fn a_long_title_ends_after_one_line() {
    with_server(Editor::new(Document::new()), |client| {
        let title = json!({
            "text": "A long title that needs several lines", "width": 120.0, "font_size": 20.0,
            "line_height": 24.0, "italic": true, "letter_spacing": -2.0, "max_lines": 1,
        });
        let id = read_back(client, "text", title);
        let read = set(client, &id, json!({ "font_weight": 600 })).unwrap();
        assert_eq!(read["height"], 24.0, "{read}");
        let read = set(client, &id, json!({ "max_lines": 0 })).unwrap();
        assert!(read["height"].as_f64().unwrap() > 24.0, "{read}");
        let error = set(client, &id, json!({ "letter_spacing": -90 })).unwrap_err();
        assert!(error.contains("letter_spacing"), "{error}");
    });
}

#[test]
fn prices_with_tabular_numbers_have_the_same_width() {
    with_server(Editor::new(Document::new()), |client| {
        let [narrow, wide] = ["111", "888"].map(|text| {
            let price = json!({ "text": text, "font_size": 40.0, "tabular_numbers": true });
            read_back(client, "text", price)
        });
        let widths = |on: bool| {
            [&narrow, &wide].map(|id| {
                let read = set(client, id, json!({ "tabular_numbers": on })).unwrap();
                assert_eq!(read.get("tabular_numbers").is_some(), on, "{read}");
                read["width"].as_f64().unwrap()
            })
        };
        let [plain_narrow, plain_wide] = widths(false);
        assert!(plain_narrow < plain_wide);
        let [narrow, wide] = widths(true);
        assert_eq!(narrow, wide);
        let error = client.call(
            "create_layers",
            json!({ "layers": [
            { "kind": "rectangle", "props": { "tabular_numbers": true } },
        ] }),
        );
        assert!(error.unwrap_err().contains("only for texts"));
    });
}

#[test]
fn a_text_is_named_after_its_first_line() {
    with_server(Editor::new(Document::new()), |client| {
        for (text, name) in [("\n  1,111.11 \n8,888.88", "1,111.11"), (" \n ", "Text")] {
            let text = json!([{ "kind": "text", "props": { "text": text } }]);
            let made = client
                .call("create_layers", json!({ "layers": text }))
                .unwrap();
            assert_eq!(made[0]["name"], name, "{made}");
        }
    });
}

#[test]
fn a_badge_stays_in_the_corner_of_its_card() {
    with_server(Editor::new(Document::new()), |client| {
        // The card gets its width from the text and its limit.
        let card = json!({
            "kind": "frame",
            "props": { "layout": "column", "min_width": 240, "max_height": 500 },
            "children": [
                { "kind": "text", "props": { "text": "Card" } },
                { "kind": "ellipse", "props": {
                    "absolute": true, "pin_x": "end", "x": 220, "y": 8, "width": 12, "height": 12,
                } },
            ],
        });
        let card = client
            .call("create_layers", json!({ "layers": [card] }))
            .unwrap()[0]
            .clone();
        let badge = &card["children"][1]["id"];
        let read = client.call("get_layers", json!({ "id": badge })).unwrap();
        assert_eq!(read["props"]["x"], 220.0, "{read}");
        assert_eq!(read["props"]["absolute"], true);
        assert_eq!(read["props"]["pin_x"], "end");
        let read = set(client, &card["id"], json!({ "min_width": 300 })).unwrap();
        assert_eq!(read["width"], 300.0, "{read}");
        let moved = set(client, badge, json!({ "y": 10 })).unwrap();
        assert_eq!([&moved["x"], &moved["y"]], [280.0, 10.0], "{moved}");

        let read = set(client, &card["id"], json!({ "min_width": 0 })).unwrap();
        assert!(read.get("min_width").is_none() && read["max_height"] == 500.0);
        let error = set(client, &card["id"], json!({ "max_width": -1 })).unwrap_err();
        assert!(error.contains("max"), "{error}");
        // Back in the column, below the text.
        let read = set(client, badge, json!({ "absolute": false })).unwrap();
        assert_eq!(read["x"], 0.0, "{read}");
    });
}

#[test]
fn a_gallery_has_columns_and_a_wide_picture() {
    with_server(Editor::new(Document::new()), |client| {
        let picture = |props: Value| {
            let mut all = json!({ "width_mode": "fill", "height": 80 });
            let new = props.as_object().unwrap().clone();
            all.as_object_mut().unwrap().extend(new);
            json!({ "kind": "rectangle", "props": all })
        };
        let gallery = json!({
            "kind": "frame",
            "props": { "layout": "grid", "columns": 3, "gap": 10, "width": 320 },
            "children": [
                picture(json!({ "cell": [1, 0, 2, 1] })), picture(json!({})), picture(json!({})),
            ],
        });
        let made = client.call("create_layers", json!({ "layers": [gallery] }));
        let id = made.unwrap()[0]["id"].clone();
        let read = || client.call("get_layers", json!({ "id": id })).unwrap();
        let all = read();
        let places: Vec<_> = (0..3)
            .map(|child| {
                let props = &all["children"][child]["props"];
                ["x", "y", "width"].map(|name| props[name].as_f64().unwrap())
            })
            .collect();
        let wanted = [[110.0, 0.0, 210.0], [0.0, 0.0, 100.0], [0.0, 90.0, 100.0]];
        assert_eq!(places, wanted, "{all}");
        assert_eq!(all["props"]["columns"], json!(["1fr", "1fr", "1fr"]));
        assert_eq!(all["props"]["height"], 170.0);

        // Everything that was read is accepted again.
        let same = json!({ "id": id, "props": all["props"] });
        let child = &all["children"][0];
        let same = [same, json!({ "id": child["id"], "props": child["props"] })];
        client
            .call("update_layers", json!({ "updates": same }))
            .unwrap();
        assert_eq!(read(), all);

        let mixed = json!({ "columns": ["2fr", 50.0, "hug"], "rows": [40.0], "row_gap": 4 });
        let props = set(client, &id, mixed).unwrap();
        assert_eq!(props["columns"], json!(["2fr", 50.0, "hug"]));
        assert_eq!(
            [&props["rows"][0], &props["row_gap"], &props["gap"]],
            [40.0, 4.0, 10.0]
        );
        let free = set(client, &child["id"], json!({ "cell": [] })).unwrap();
        assert!(free.get("cell").is_none());

        for (props, reason) in [
            (json!({ "columns": [] }), "columns"),
            (json!({ "columns": 0 }), "columns"),
            (json!({ "columns": 60000 }), "columns"),
            (json!({ "columns": ["wide"] }), "hug"),
            (json!({ "rows": [-1] }), "rows"),
            (json!({ "columns": "three" }), "a list such as"),
            (json!({ "spread": true }), "spread"),
            (json!({ "layout": "row", "columns": 2 }), "need the layout"),
            (json!({ "cell": [1, 2] }), "four numbers"),
            (json!({ "cell": [0, 0, 0, 1] }), "cell"),
        ] {
            let error = set(client, &id, props).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
        // A grid becomes a row and a grid again.
        let row = set(client, &id, json!({ "layout": "row", "gap": 6 })).unwrap();
        assert!(row.get("columns").is_none());
        let grid = set(client, &id, json!({ "layout": "grid" })).unwrap();
        assert_eq!([&grid["gap"], &grid["row_gap"]], [6.0, 6.0]);
    });
}

#[test]
fn gradients_keep_their_angle() {
    with_server(Editor::new(Document::new()), |client| {
        let theme = json!({ "collection": "Theme", "variables": [
            { "name": "accent", "kind": "color", "values": { "Mode 1": "#4F46E5" } },
        ] });
        let color = client.call("set_variables", theme).unwrap()[0]["id"].clone();
        let gradient = json!({ "gradient": "linear", "angle": 135.0, "stops": [
            { "at": 0.0, "color": color }, { "at": 1.0, "color": "#7C3AEDFF" },
        ] });
        // The size is known only after the text has its place.
        let card = json!({
            "kind": "frame",
            "props": { "layout": "row", "padding": [10, 80, 10, 80], "fill": gradient },
            "children": [{ "kind": "text", "props": { "text": "Card", "fill": gradient } }],
        });
        let made = client
            .call("create_layers", json!({ "layers": [card] }))
            .unwrap()[0]
            .clone();
        let id = &made["id"];
        let read = client.call("get_layers", json!({ "id": id })).unwrap();
        assert_eq!(read["props"]["fill"], gradient);
        assert_eq!(read["children"][0]["props"]["fill"], gradient);
        assert!(read.get("also").is_none(), "{read}");

        let radial =
            json!({ "gradient": "radial", "stops": [{ "at": 0.5, "color": "#000000FF" }] });
        assert_eq!(
            set(client, id, json!({ "fill": radial })).unwrap()["fill"],
            radial
        );
        let stop = |at: f64, color: &str| json!([{ "at": at, "color": color }]);
        for (fill, reason) in [
            (json!({ "gradient": "linear", "stops": [] }), "fill"),
            (
                json!({ "gradient": "linear", "stops": stop(2.0, "#000000") }),
                "fill",
            ),
            (
                json!({ "gradient": "linear", "stops": stop(0.0, "red") }),
                "#RRGGBB",
            ),
            (
                json!({ "gradient": "linear", "stops": stop(0.0, "none") }),
                "transparent",
            ),
            (
                json!({ "gradient": "radial", "angle": 5, "stops": stop(0.0, "#000000") }),
                "angle",
            ),
            (json!({ "gradient": "wavy" }), "a gradient such as"),
            (json!(7), "a gradient such as"),
        ] {
            let error = set(client, id, json!({ "fill": fill })).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
    });
}

#[test]
fn a_number_and_its_unit_stand_on_one_line() {
    with_server(Editor::new(Document::new()), |client| {
        let text = |text: &str, size: f64, height: f64| {
            json!({ "kind": "text",
                "props": { "text": text, "font_size": size, "line_height": height } })
        };
        let value = json!({
            "kind": "frame", "props": { "layout": "row", "align_y": "baseline" },
            "children": [text("21.6", 34.0, 40.0), text("MW", 14.0, 20.0)],
        });
        let made = client.call("create_layers", json!({ "layers": [value] }));
        let id = made.unwrap()[0]["id"].clone();
        let read = || client.call("get_layers", json!({ "id": id })).unwrap();
        let unit = || read()["children"][1]["props"]["y"].as_f64().unwrap();
        // Lower than in the middle, but higher than at the bottom.
        assert!((10.5..19.5).contains(&unit()), "{}", unit());

        let same = json!({ "id": id, "props": read()["props"] });
        client
            .call("update_layers", json!({ "updates": [same] }))
            .unwrap();
        assert_eq!(read()["props"]["align_y"], "baseline");
        set(client, &id, json!({ "align_y": "end" })).unwrap();
        assert_eq!(unit(), 20.0);
        for layout in ["column", "grid"] {
            let wrong = json!({ "layout": layout, "align_y": "baseline" });
            let error = set(client, &id, wrong).unwrap_err();
            assert!(error.contains("needs the layout"), "{error}");
        }
    });
}

#[test]
fn tags_continue_in_another_row() {
    with_server(Editor::new(Document::new()), |client| {
        let tag = json!({ "kind": "rectangle", "props": { "width": 40, "height": 20 } });
        let tags = json!({
            "kind": "frame",
            "props": { "layout": "row", "gap": 10, "wrap": true, "width": 100 },
            "children": [tag, tag, tag],
        });
        let made = client.call("create_layers", json!({ "layers": [tags] }));
        let id = made.unwrap()[0]["id"].clone();
        let read = || client.call("get_layers", json!({ "id": id })).unwrap();
        let last = || ["x", "y"].map(|name| read()["children"][2]["props"][name].clone());
        assert_eq!(last(), [0.0, 30.0]);
        let props = set(client, &id, json!({ "row_gap": 4 })).unwrap();
        assert_eq!([&props["gap"], &props["row_gap"]], [10.0, 4.0]);
        assert_eq!(last(), [0.0, 24.0]);
        assert_eq!(read()["props"]["height"], 44.0);

        let before = read();
        let same = json!({ "id": id, "props": before["props"] });
        client
            .call("update_layers", json!({ "updates": [same] }))
            .unwrap();
        assert_eq!(read(), before);
        let props = set(client, &id, json!({ "wrap": false })).unwrap();
        assert!(props.get("wrap").is_none() && props.get("row_gap").is_none());
        assert_eq!(last(), [100.0, 0.0]);
        for wrong in [
            json!({ "row_gap": 4 }),
            json!({ "layout": "column", "wrap": true }),
            json!({ "layout": "none", "wrap": true }),
        ] {
            let error = set(client, &id, wrong).unwrap_err();
            assert!(error.contains("layout"), "{error}");
        }
    });
}

#[test]
fn a_missing_font_gets_a_warning() {
    with_server(Editor::new(Document::new()), |client| {
        let text = |font: &str| json!({ "kind": "text", "props": { "text": "A", "font": font } });
        let row = json!({ "kind": "frame", "children": [text("Inter"), text("Nonsense Sans")] });
        let made = client.call("create_layers", json!({ "layers": [row] }));
        let made = made.unwrap()[0]["children"].clone();
        assert!(made[0].get("warning").is_none());
        let warning = made[1]["warning"].as_str().unwrap();
        assert!(warning.contains("Nonsense Sans"), "{warning}");

        let updates = json!([{ "id": made[0]["id"], "props": { "font": "Other" } }]);
        let changed = client.call("update_layers", json!({ "updates": updates }));
        assert!(changed.unwrap()[0].get("warning").is_some());
        let styles = json!([{ "name": "Title", "font": "Other" }, { "name": "Text" }]);
        let styles = client.call("set_text_styles", json!({ "styles": styles }));
        let styles = styles.unwrap();
        assert!(styles[0].get("warning").is_some() && styles[1].get("warning").is_none());
    });
}

#[test]
fn texts_scrolling_and_colors_have_more_words() {
    with_server(Editor::new(Document::new()), |client| {
        let list = json!({
            "text": "One\nTwo", "underline": true, "text_case": "upper", "list": "bullets",
            "paragraph_spacing": 8.0,
        });
        let text = read_back(client, "text", list);
        let plain = json!({ "underline": false, "text_case": "original", "list": "none",
            "paragraph_spacing": 0 });
        let props = set(client, &text, plain).unwrap();
        for name in ["underline", "text_case", "list", "paragraph_spacing"] {
            assert!(props.get(name).is_none(), "{props}");
        }
        read_back(
            client,
            "frame",
            json!({ "scroll": "vertical", "blend": "soft_light" }),
        );
        read_back(client, "polygon", json!({ "points": 6, "mask": "outline" }));
        let shape = read_back(client, "ellipse", json!({ "when_scrolled": "sticks" }));
        let props = set(
            client,
            &shape,
            json!({ "when_scrolled": "moves", "mask": "none" }),
        );
        assert!(props.unwrap().get("when_scrolled").is_none());
        for (wrong, reason) in [
            (json!({ "scroll": "both" }), "only frames"),
            (json!({ "points": 5 }), "only polygons"),
            (json!({ "blend": "shiny" }), "soft_light"),
            (json!({ "list": "numbers" }), "only for texts"),
        ] {
            let error = set(client, &shape, wrong).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    });
}

#[test]
fn groups_and_sections_hold_layers() {
    with_server(Editor::new(Document::new()), |client| {
        let shape = json!({ "kind": "polygon", "props": { "x": 0, "y": 0 } });
        let group = json!({ "kind": "group", "props": { "x": 20, "y": 30 }, "children": [shape] });
        let section = json!({ "kind": "section",
            "props": { "name": "Icons", "width": 400, "height": 300 }, "children": [group] });
        let made = client.call("create_layers", json!({ "layers": [section] }));
        let made = made.unwrap()[0].clone();
        let group_made = &made["children"][0];
        assert_eq!(group_made["box"], json!([20.0, 30.0, 100.0, 100.0]));
        let read = client
            .call("get_layers", json!({ "id": made["id"] }))
            .unwrap();
        assert_eq!(read["kind"], "section");
        assert_eq!(read["children"][0]["kind"], "group");

        let error = set(client, &group_made["id"], json!({ "fill": "#FF0000" })).unwrap_err();
        assert!(error.contains("a group has none"), "{error}");
        let frame = json!({ "kind": "frame", "children": [{ "kind": "section" }] });
        for wrong in [json!({ "kind": "group" }), frame] {
            let made = client.call("create_layers", json!({ "layers": [wrong] }));
            made.unwrap_err();
        }
    });
}

#[test]
fn the_long_list_of_properties_is_sent_once() {
    with_server(Editor::new(Document::new()), |client| {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }).to_string();
        let answer = client.post(&client.headers(), body.as_bytes()).body;
        assert_eq!(answer.matches("The name of a font family").count(), 1);
        println!("{} KB of descriptions", answer.len() / 1000);
    });
}

#[test]
fn locked_layers_are_protected() {
    with_server(Editor::new(Document::new()), |client| {
        let made = client.call("create_layers", json!({ "layers": [row()] }));
        let made = made.unwrap()[0].clone();
        let (id, inside) = (&made["id"], &made["children"][1]["id"]);
        set(client, id, json!({ "locked": true })).unwrap();
        let shape = json!([{ "kind": "ellipse" }]);
        for (tool, arguments) in [
            (
                "update_layers",
                json!({ "updates": [{ "id": inside, "props": { "text": "A" } }] }),
            ),
            ("delete_layers", json!({ "ids": [id] })),
            ("move_layers", json!({ "ids": [inside], "parent": "p0" })),
            ("create_layers", json!({ "parent": id, "layers": shape })),
            ("create_component", json!({ "id": id })),
        ] {
            let error = client.call(tool, arguments).unwrap_err();
            assert!(error.contains("\"Row\" is locked"), "{tool}: {error}");
        }
        // A copy is no change of the original.
        client
            .call("duplicate_layers", json!({ "ids": [id] }))
            .unwrap();
        set(client, id, json!({ "locked": false, "gap": 20 })).unwrap();
        set(client, inside, json!({ "text": "A" })).unwrap();
    });
}
