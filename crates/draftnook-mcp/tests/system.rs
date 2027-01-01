//! Components, variants and variables.
#![allow(clippy::unwrap_used)]

mod common;

use common::{Client, marlow, with_server};
use draftnook_doc::kurbo::Rect;
use draftnook_doc::{
    Blur, Color, Document, DocumentKind, Effect, EffectKind, Node, Parent, Texture,
};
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

#[test]
fn several_instances_get_their_own_labels_in_one_step() {
    let mut before = 0;
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let label = json!({ "kind": "text", "props": { "text": "Label" } });
        let button = |name: &str| {
            json!({
                "kind": "frame", "children": [label],
                "props": { "name": name, "layout": "row", "padding": [8, 16, 8, 16] },
            })
        };
        let make = |layer: Value| {
            let made = client.call("create_layers", json!({ "layers": [layer] }));
            made.unwrap()[0].clone()
        };
        let component = |layer: &Value| {
            let new = json!({ "id": layer["id"] });
            client.call("create_component", new).unwrap();
        };
        let button = make(button("Button"));
        component(&button);
        let (id, label) = (&button["id"], &button["children"][0]["id"]);
        let new = |text: &str| {
            json!({
                "component": id, "props": { "name": text, "width": 200 },
                "inside": [{ "id": label, "props": { "text": text } }],
            })
        };
        let all = json!([new("Save"), new("Cancel"), new("Delete")]);
        let made = client.call("create_instances", json!({ "instances": all }));
        let made = made.unwrap();
        for (made, text) in made
            .as_array()
            .unwrap()
            .iter()
            .zip(["Save", "Cancel", "Delete"])
        {
            assert_eq!(
                (&made["name"], &made["box"][2]),
                (&json!(text), &json!(200.0))
            );
            let read = client.call("get_layers", json!({ "id": made["id"] }));
            assert_eq!(read.unwrap()["children"][0]["props"]["text"], text);
        }
        let page = client.call("get_layers", json!({ "depth": 1 })).unwrap();
        let names = page["children"].as_array().unwrap().iter();
        let names: Vec<_> = names.map(|layer| layer["props"]["name"].clone()).collect();
        assert_eq!(names, ["Button", "Save", "Cancel", "Delete"]);

        // A label in an instance in a component.
        let card = make(json!({ "kind": "frame", "props": { "name": "Card" } }));
        let inner = json!({ "component": id, "parent": card["id"] });
        let inner = client.call("create_instance", inner).unwrap();
        let deep = &inner[0]["children"][0]["id"];
        component(&card);
        let mut new = json!({
            "component": card["id"], "inside": [{ "id": deep, "props": { "text": "Deep" } }],
        });
        let short = client.call("create_instance", new.clone()).unwrap();
        assert_eq!(short[0]["children"][0]["child_count"], 1);
        new["depth"] = json!(5);
        let made = client.call("create_instance", new.clone()).unwrap();
        let shown = &made[0]["children"][0]["children"][0]["id"];
        let read = client.call("get_layers", json!({ "id": shown })).unwrap();
        assert_eq!(read["props"]["text"], "Deep");

        // One wrong instance stops all of them.
        new["inside"][0]["id"] = card["id"].clone();
        let error = client.call("create_instance", new).unwrap_err();
        assert!(error.contains("not in the component \"Card\""), "{error}");
        let wrong = json!({
            "component": id, "inside": [{ "id": label, "props": { "radius": 4 } }],
        });
        let both = json!({ "instances": [{ "component": id }, wrong] });
        let error = client.call("create_instances", both).unwrap_err();
        assert!(
            error.contains("Instance 2: inside") && error.contains("radius"),
            "{error}"
        );
        let page = client.call("list_pages", json!({})).unwrap();
        before = page[0]["layers"].as_u64().unwrap();
        client
            .call("create_instances", json!({ "instances": all }))
            .unwrap();
    });
    let count = |editor: &Editor| editor.document().pages()[0].children.len() as u64;
    assert_eq!(count(&editor), before + 3);
    editor.run(Command::Undo);
    assert_eq!(count(&editor), before);
}

#[test]
fn an_instance_starts_as_the_wanted_variant() {
    with_server(marlow(), |client| {
        let all = client.call("list_components", json!({})).unwrap();
        let all = all["items"].as_array().unwrap();
        let variants = all.iter().filter(|all| all.get("variant_of").is_some());
        let variants: Vec<_> = variants.collect();
        let value = |component: &Value| {
            let name = component["name"]
                .as_str()
                .unwrap()
                .split(", ")
                .next()
                .unwrap();
            let (name, value) = name.split_once('=').unwrap();
            (name.to_owned(), value.to_owned())
        };
        let first = variants[0];
        let (name, old) = value(first);
        let is_other = |other: &&&Value| {
            other["variant_of"] == first["variant_of"]
                && value(other).0 == name
                && value(other).1 != old
        };
        let (_, new) = value(variants.iter().find(is_other).unwrap());
        let made = json!({ "component": first["id"], "values": { &name: new } });
        let made = client.call("create_instance", made).unwrap();
        let read = client
            .call("get_layers", json!({ "id": made[0]["id"] }))
            .unwrap();
        let shown = all
            .iter()
            .find(|all| all["id"] == read["component"])
            .unwrap();
        assert_eq!(value(shown), (name.clone(), new));
        let wrong = json!({ "component": first["id"], "values": { &name: "Nonsense" } });
        let error = client.call("create_instance", wrong).unwrap_err();
        assert!(error.contains(&old), "{error}");
    });
}

#[test]
fn a_shadow_changes_its_color_with_the_mode() {
    let editor = with_server(Editor::new(Document::new()), |client| {
        let theme = json!({ "collection": "Theme", "modes": ["Light", "Dark"], "variables": [
            { "name": "shadow", "kind": "color", "values": { "Light": "#0000001F", "Dark": "#FF0000FF" } },
        ] });
        let color = client.call("set_variables", theme).unwrap()[0]["id"].clone();
        let effects = json!([
            { "kind": "drop_shadow", "x": 0.0, "y": 8.0, "blur": 24.0, "spread": -2.0, "color": color },
            { "kind": "background_blur", "blur": 20.0 },
        ]);
        let card = json!({ "kind": "frame", "props": { "effects": effects } });
        let made = client
            .call("create_layers", json!({ "layers": [card] }))
            .unwrap();
        let id = &made[0]["id"];
        let read = || client.call("get_layers", json!({ "id": id })).unwrap();
        assert_eq!(read()["props"]["effects"], effects);

        let set = |effects: Value| {
            let updates = json!([{ "id": id, "props": { "effects": effects } }]);
            client.call("update_layers", json!({ "updates": updates }))
        };
        for (effects, reason) in [
            (json!([{ "kind": "glow" }]), "drop_shadow"),
            (json!([{ "kind": "drop_shadow", "blur": 4 }]), "color"),
            (
                json!([{ "kind": "drop_shadow", "color": "none" }]),
                "needs a color",
            ),
            (json!([{ "kind": "layer_blur", "blur": -1 }]), "effects"),
            (
                json!([{ "kind": "layer_blur", "blur": 1, "color": "#000000" }]),
                "color",
            ),
        ] {
            let error = set(effects).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
        set(json!([])).unwrap();
        assert!(read()["props"].get("effects").is_none());
        set(effects).unwrap();
        let mode = json!({ "id": id, "collection": "Theme", "mode": "Dark" });
        client.call("set_mode", mode).unwrap();
    });
    let (_, node) = editor.document().nodes().next().unwrap();
    let EffectKind::DropShadow(shadow) = &node.effects[0].kind else {
        panic!("{:?}", node.effects);
    };
    assert_eq!(shadow.color.plain(), Color::hex(0xFF0000));
}

#[test]
fn effects_without_a_word_for_agents_are_not_lost() {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let rect = Rect::new(0.0, 0.0, 50.0, 50.0);
    let mut node = Node::rectangle(page, "Paper", rect, Color::hex(0));
    let texture = Texture {
        size: 4.0,
        depth: 2.0,
    };
    node.effects = vec![
        Effect::new(EffectKind::LayerBlur(Blur::new(2.0))),
        Effect::new(EffectKind::Texture(texture)),
    ];
    let id = document.add_node(node).unwrap();
    with_server(Editor::new(document), |client| {
        let id = serde_json::to_string(&id).unwrap();
        let read = client.call("get_layers", json!({ "id": id })).unwrap();
        assert_eq!(read["also"], json!(["effects: a layer blur, texture"]));
        let set = |effects: Value| {
            let updates = json!([{ "id": id, "props": { "effects": effects } }]);
            client.call("update_layers", json!({ "updates": updates }))
        };
        let blur = json!([{ "kind": "layer_blur", "blur": 1 }]);
        assert!(set(blur.clone()).unwrap_err().contains("texture"));
        set(json!([])).unwrap();
        set(blur).unwrap();
    });
}

#[test]
fn mask_fade_can_be_read_and_written_by_mcp_and_script() {
    with_server(Editor::new(Document::new()), |client| {
        let created = client
            .call(
                "create_layers",
                json!({
                    "layers": [{ "kind": "rectangle", "props": { "name": "Banner", "width": 400, "height": 200 } }]
                }),
            )
            .unwrap();
        let id = created[0]["id"].as_str().unwrap().to_owned();
        let set = |effects: Value| {
            let updates = json!([{ "id": id, "props": { "effects": effects } }]);
            client.call("update_layers", json!({ "updates": updates }))
        };

        // 1. JSON MCP write + read round-trip
        let effects = json!([
            { "kind": "layer_blur", "blur": 6.0 },
            {
                "kind": "mask_fade",
                "x": [
                    { "offset": 0.05, "alpha": 0.0 },
                    { "offset": 0.45, "alpha": 1.0 },
                    { "offset": 0.55, "alpha": 1.0 },
                    { "offset": 0.95, "alpha": 0.0 }
                ],
                "y": [
                    { "offset": 0.45, "alpha": 1.0 },
                    { "offset": 0.95, "alpha": 0.0 }
                ]
            }
        ]);
        set(effects.clone()).unwrap();
        let read = client.call("get_layers", json!({ "id": id })).unwrap();
        assert_eq!(read["props"]["effects"], effects);

        // 2. Invalid MaskFade stops are rejected cleanly
        for bad in [
            json!([{ "kind": "mask_fade", "x": [{ "offset": 0.8, "alpha": 1.0 }, { "offset": 0.2, "alpha": 0.0 }] }]),
            json!([{ "kind": "mask_fade", "y": [{ "offset": 1.5, "alpha": 0.0 }] }]),
            json!([{ "kind": "mask_fade", "y": [{ "offset": 0.5, "alpha": -0.1 }] }]),
        ] {
            let err = set(bad).unwrap_err();
            assert!(
                err.contains("mask_fade"),
                "expected mask_fade error, got: {err}"
            );
        }

        // 3. /mcp/script read (tree) + single-axis edit + clear preserving blur
        let tree = client.look(&format!("tree {id}"));
        assert!(
            tree.contains("blur=6")
                && tree.contains("mask_fade=x:5%@0,45%@1,55%@1,95%@0;y:45%@1,95%@0"),
            "unexpected tree:\n{tree}"
        );

        client.edit(&format!("{id} mask_fade=y:40%@1,100%@0"));
        let tree = client.look(&format!("tree {id}"));
        assert!(
            tree.contains("blur=6") && tree.contains("mask_fade=y:40%@1,100%@0"),
            "unexpected tree after single-axis edit:\n{tree}"
        );

        client.edit(&format!("{id} mask_fade=none"));
        let tree = client.look(&format!("tree {id}"));
        assert!(
            tree.contains("blur=6") && !tree.contains("mask_fade="),
            "unexpected tree after clear:\n{tree}"
        );
    });
}

#[test]
fn texts_follow_their_style() {
    with_server(Editor::new(Document::new()), |client| {
        let styles = |styles: Value| client.call("set_text_styles", json!({ "styles": styles }));
        let scale = styles(json!([
            { "name": "Title", "font_size": 32, "font_weight": 700, "line_height": 40, "letter_spacing": -2 },
            { "name": "Body" },
        ]));
        let scale = scale.unwrap();
        let [title, body] = [0, 1].map(|index| scale[index]["id"].clone());
        let texts = [&title, &title, &body].map(
            |style| json!({ "kind": "text", "props": { "text": "Label", "text_style": style } }),
        );
        let made = client
            .call("create_layers", json!({ "layers": texts }))
            .unwrap();
        assert_eq!(made[0]["box"][3], 40.0, "{made}");
        let read = |index: usize| {
            let layer = client
                .call("get_layers", json!({ "id": made[index]["id"] }))
                .unwrap();
            layer["props"].clone()
        };
        assert_eq!(
            [&read(0)["text_style"], &read(2)["text_style"]],
            [&title, &body]
        );
        // What was read creates the same layer.
        let copy = json!({ "kind": "text", "props": read(0) });
        let copy = client
            .call("create_layers", json!({ "layers": [copy] }))
            .unwrap();
        let copy = client
            .call("get_layers", json!({ "id": copy[0]["id"] }))
            .unwrap();
        assert_eq!(copy["props"], read(0));

        // Only the size changes, in all texts with this style.
        styles(json!([{ "name": "Title", "font_size": 24, "line_height": 30 }])).unwrap();
        for index in [0, 1] {
            assert_eq!(
                [&read(index)["font_size"], &read(index)["height"]],
                [24.0, 30.0]
            );
            assert_eq!(read(index)["font_weight"], 700);
        }
        let list = client.call("list_styles", json!({})).unwrap();
        let first = json!({
            "id": title, "kind": "text", "name": "Title",
            "values": {
                "font": "Inter", "font_size": 24.0, "font_weight": 700,
                "line_height": 30.0, "letter_spacing": -2.0,
            },
        });
        assert_eq!(list["items"][0], first);

        let set = |index: usize, props: Value| {
            let updates = json!([{ "id": made[index]["id"], "props": props }]);
            client.call("update_layers", json!({ "updates": updates }))
        };
        for (error, reason) in [
            (
                set(2, json!({ "text_style": title, "font_size": 50 })),
                "Title",
            ),
            (
                set(0, json!({ "text_style": title, "font_size": 50 })),
                "Title",
            ),
            (set(0, json!({ "text_style": "s999" })), "list_styles"),
            (styles(json!([{ "name": " " }])), "letters"),
            (
                styles(json!([{ "name": "New", "font_size": -1 }])),
                "font_size",
            ),
        ] {
            let error = error.unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
        // Separated, both keep their look.
        set(0, json!({ "text_style": "none" })).unwrap();
        set(1, json!({ "font_weight": 500 })).unwrap();
        styles(json!([{ "name": "Title", "font_size": 80 }])).unwrap();
        for index in [0, 1] {
            let props = read(index);
            assert_eq!(props["font_size"], 24.0);
            assert!(props.get("text_style").is_none(), "{props}");
        }
        set(1, json!({ "text_style": body })).unwrap();
        assert_eq!(read(1)["font_size"], 16.0);
    });
}

#[test]
fn a_text_in_an_instance_gets_another_style() {
    with_server(Editor::new(Document::new()), |client| {
        let new = json!({ "styles": [{ "name": "Big", "font_size": 40 }] });
        let big = client.call("set_text_styles", new).unwrap()[0]["id"].clone();
        let id = frame(client, "Button");
        client
            .call("create_component", json!({ "id": id }))
            .unwrap();
        let read = |id: &Value| {
            let all = client.call("get_layers", json!({ "id": id })).unwrap();
            all["children"][0].clone()
        };
        let inside =
            json!([{ "id": read(&id)["id"], "props": { "text_style": big, "text": "Mine" } }]);
        let new = json!({ "component": id, "inside": inside });
        let instance = client.call("create_instance", new).unwrap()[0]["id"].clone();
        let props = read(&instance)["props"].clone();
        assert_eq!(
            [&props["text"], &props["text_style"]],
            [&json!("Mine"), &big]
        );
        assert_eq!(props["font_size"], 40.0);
        assert_eq!(read(&id)["props"]["font_size"], 16.0);
        // The component still decides what the text says elsewhere.
        let label = json!([{ "id": read(&id)["id"], "props": { "fill": "#FF0000" } }]);
        client
            .call("update_layers", json!({ "updates": label }))
            .unwrap();
        assert_eq!(read(&instance)["props"]["fill"], "#FF0000FF");
    });
}

/// Two components with labels, as the IDs of the components.
fn two_components(client: &Client) -> [Value; 2] {
    ["Off", "On"].map(|name| {
        let id = frame(client, name);
        let created = client.call("create_component", json!({ "id": id }));
        created.unwrap()[0]["id"].clone()
    })
}

#[test]
fn components_become_variants() {
    with_server(Editor::new(Document::new()), |client| {
        let [off, on] = two_components(client);
        let create = |client: &Client, first: Value, second: Value| {
            let variants = json!([{ "id": off, "values": first }, { "id": on, "values": second }]);
            client.call(
                "create_variants",
                json!({ "name": "Toggle", "variants": variants }),
            )
        };
        for (first, second, reason) in [
            (
                json!({ "State": "Off" }),
                json!({ "State": "Off" }),
                "same values",
            ),
            (
                json!({ "State": "Off" }),
                json!({ "Size": "Big" }),
                "other properties",
            ),
            (
                json!({ "State": "Off" }),
                json!({ "State": "a=b" }),
                "without =",
            ),
            (json!({}), json!({}), "needs values"),
        ] {
            let error = create(client, first, second).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
        // Too far apart: with its margin, the set would be too large. No part of it remains.
        let place = |x: f64| {
            let updates = json!([{ "id": on, "props": { "x": x } }]);
            let moved = client.call("update_layers", json!({ "updates": updates }));
            moved.unwrap();
        };
        place(9_999_950.0);
        let before = client.call("get_layers", json!({})).unwrap();
        let error = create(client, json!({ "State": "Off" }), json!({ "State": "On" }));
        assert!(error.unwrap_err().contains("Nothing was changed"));
        assert_eq!(client.call("get_layers", json!({})).unwrap(), before);
        place(100.0);

        let set = create(client, json!({ "State": "Off" }), json!({ "State": "On" })).unwrap();
        assert_eq!(set[0]["name"], "Toggle");
        assert_eq!(set[0]["children"][1]["name"], "State=On");
        let again = create(client, json!({ "State": "Off" }), json!({ "State": "On" }));
        assert!(again.unwrap_err().contains("already a variant"));

        // One more, in the way that the description says.
        let new = json!({ "parent": set[0]["id"], "layers": [
            { "kind": "frame", "props": { "name": "State=Broken", "width": 50, "height": 30 } },
        ]});
        let broken = client.call("create_layers", new).unwrap()[0]["id"].clone();
        client
            .call("create_component", json!({ "id": broken }))
            .unwrap();

        let created = client.call("create_instance", json!({ "component": off }));
        let id = created.unwrap()[0]["id"].clone();
        for (value, component) in [("On", &on), ("Broken", &broken)] {
            let new = json!({ "id": id, "values": { "State": value } });
            client.call("set_variant", new).unwrap();
            let read = client.call("get_layers", json!({ "id": id })).unwrap();
            assert_eq!(read["component"], *component);
        }
    });
}

#[test]
fn creating_variants_is_one_undo_step() {
    with_server(Editor::new(Document::new()), |client| {
        let [off, on] = two_components(client);
        let before = client.call("get_layers", json!({})).unwrap();
        let variants = json!([
            { "id": on, "values": { "State": "On" } },
            { "id": off, "values": { "State": "Off" } },
        ]);
        let new = json!({ "name": "Toggle", "variants": variants });
        let set = client.call("create_variants", new).unwrap();
        // The first one is the default.
        assert_eq!(set[0]["children"][0]["id"], on);
        client.call("undo", json!({})).unwrap();
        assert_eq!(client.call("get_layers", json!({})).unwrap(), before);
    });
}

#[test]
fn layers_name_the_variables_they_follow() {
    with_server(Editor::new(Document::new()), |client| {
        let new = json!({ "collection": "Sizes", "variables": [
            { "name": "a", "kind": "number", "values": { "Mode 1": 8 } },
            { "name": "b", "kind": "number", "values": { "Mode 1": 4 } },
        ]});
        let created = client.call("set_variables", new).unwrap();
        let [a, b] = [0, 1].map(|index| created[index]["id"].clone());
        let id = frame(client, "Card");
        let read = |client: &Client| {
            client.call("get_layers", json!({ "id": id })).unwrap()["bindings"].clone()
        };
        assert_eq!(read(client), Value::Null);
        let bind = |property: &str, variable: &Value| {
            let new = json!({ "id": id, "property": property, "variable": variable });
            client.call("bind_variable", new).unwrap();
            read(client)
        };
        bind("radius", &a);
        assert_eq!(bind("padding", &a), json!({ "padding": a, "radius": a }));
        // With a different one, each side is named.
        let sides = json!({
            "padding_top": b, "padding_right": a, "padding_bottom": a, "padding_left": a,
            "radius": a,
        });
        assert_eq!(bind("padding_top", &b), sides);
        bind("padding", &Value::Null);
        assert_eq!(bind("radius", &Value::Null), Value::Null);
    });
}

/// A button with an icon and a label, two icons, and the IDs of the layers inside.
fn button(client: &Client) -> [Value; 5] {
    let [star, heart] = ["Star", "Heart"].map(|name| {
        let id = frame(client, name);
        let component = json!({ "id": id });
        client.call("create_component", component).unwrap()[0]["id"].clone()
    });
    let button = frame(client, "Button");
    let icon = json!({ "component": star, "parent": button });
    let icon = client.call("create_instance", icon).unwrap()[0]["id"].clone();
    let button = client.call("create_component", json!({ "id": button }));
    let button = button.unwrap()[0]["id"].clone();
    let read = client.call("get_layers", json!({ "id": button })).unwrap();
    let label = read["children"][0]["id"].clone();
    [button, label, icon, star, heart]
}

#[test]
fn an_instance_gets_another_label_and_icon() {
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let [button, label, icon, star, heart] = button(client);
        let property = |layer: &Value, kind: &str, name: &str| {
            let new = json!({ "layer": layer, "kind": kind, "name": name });
            client.call("create_property", new)
        };
        for (layer, kind, name) in [
            (&label, "text", "Label"),
            (&icon, "component", "Icon"),
            (&icon, "visible", "Show icon"),
        ] {
            property(layer, kind, name).unwrap();
        }
        for (layer, kind, name, reason) in [
            (&icon, "text", "Other", "text layer"),
            (&label, "component", "Other", "instance"),
            (&label, "visible", "Label", "another kind"),
            (&button, "visible", "Other", "inside of a component"),
        ] {
            let error = property(layer, kind, name).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }

        let values = json!({ "Label": "Like", "Icon": heart });
        let new = json!({ "component": button, "values": values });
        let made = client.call("create_instance", new).unwrap()[0]["id"].clone();
        let read = || client.call("get_layers", json!({ "id": made })).unwrap();
        let shown = read();
        let all = json!({ "Label": "Like", "Icon": heart, "Show icon": true });
        assert_eq!(shown["values"], all);
        assert_eq!(shown["children"][0]["props"]["text"], "Like");
        assert_eq!(shown["children"][1]["component"], heart);

        let change =
            |values: Value| client.call("set_variant", json!({ "id": made, "values": values }));
        change(json!({ "Show icon": false, "Icon": star, "Label": "Star" })).unwrap();
        let all = json!({ "Label": "Star", "Icon": star, "Show icon": false });
        assert_eq!(read()["values"], all);
        client.call("undo", json!({})).unwrap();
        assert_eq!(read(), shown);
        for (wrong, reason) in [
            (json!({ "Label": true }), "must be a text"),
            (json!({ "Show icon": "yes" }), "true or false"),
            (json!({ "Icon": label }), "no component"),
            (json!({ "Size": "Large" }), "The properties are"),
        ] {
            let error = change(wrong).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
        assert_eq!(read(), shown);
    });
    assert!(editor.selection().is_empty());
    editor.run(Command::Undo);
}

#[test]
fn variants_share_a_property() {
    with_server(Editor::new(Document::new()), |client| {
        let components = two_components(client);
        let variants: Vec<_> = components
            .iter()
            .zip(["Off", "On"])
            .map(|(id, state)| json!({ "id": id, "values": { "State": state } }))
            .collect();
        let set = json!({ "name": "Toggle", "variants": variants });
        client.call("create_variants", set).unwrap();
        for id in &components {
            let read = client.call("get_layers", json!({ "id": id })).unwrap();
            let layer = &read["children"][0]["id"];
            let new = json!({ "layer": layer, "kind": "text", "name": "Label" });
            client.call("create_property", new).unwrap();
            let new = json!({ "layer": layer, "kind": "text", "name": "State" });
            let error = client.call("create_property", new).unwrap_err();
            assert!(error.contains("variants already use it"), "{error}");
        }
        let new = json!({ "component": components[0], "values": { "Label": "Wifi" } });
        let made = client.call("create_instance", new).unwrap()[0]["id"].clone();
        let read = || client.call("get_layers", json!({ "id": made })).unwrap();
        let change = json!({ "id": made, "values": { "State": "On" } });
        client.call("set_variant", change).unwrap();
        assert_eq!(read()["component"], components[1]);
        assert_eq!(read()["children"][0]["props"]["text"], "Wifi");
        // Both in one request.
        let change = json!({ "id": made, "values": { "State": "Off", "Label": "Sound" } });
        client.call("set_variant", change).unwrap();
        assert_eq!(read()["component"], components[0]);
        assert_eq!(read()["children"][0]["props"]["text"], "Sound");
    });
}

#[test]
fn a_shared_property_keeps_the_text_style() {
    with_server(Editor::new(Document::new()), |client| {
        let style = json!({ "name": "Label", "font_size": 12, "font_weight": 500 });
        let styles = client.call("set_text_styles", json!({ "styles": [style] }));
        let style = styles.unwrap()[0]["id"].clone();
        let components = two_components(client);
        let variants: Vec<_> = components
            .iter()
            .zip(["Off", "On"])
            .map(|(id, state)| json!({ "id": id, "values": { "State": state } }))
            .collect();
        let set = json!({ "name": "Toggle", "variants": variants });
        client.call("create_variants", set).unwrap();
        let label = |id: &Value| {
            let read = client.call("get_layers", json!({ "id": id })).unwrap();
            read["children"][0].clone()
        };
        for (id, text) in components.iter().zip(["First", "Second"]) {
            let layer = label(id)["id"].clone();
            let update = json!({ "id": layer, "props": { "text": text, "text_style": style } });
            client
                .call("update_layers", json!({ "updates": [update] }))
                .unwrap();
            let new = json!({ "layer": layer, "kind": "text", "name": "Label" });
            client.call("create_property", new).unwrap();
        }
        for id in &components {
            let props = label(id)["props"].clone();
            assert_eq!(props["text"], "First");
            assert_eq!(props["text_style"], style);
        }
    });
}

#[test]
fn variables_styles_and_pages_are_renamed_and_deleted() {
    with_server(Editor::new(Document::new()), |client| {
        let colors = json!({ "collection": "Colors", "variables": [
            { "name": "card", "kind": "color", "values": { "Mode 1": "#FF0000" } },
            { "name": "line", "kind": "color", "values": { "Mode 1": "#00FF00" } },
        ] });
        let colors = client.call("set_variables", colors).unwrap();
        let card = &colors[0]["id"];
        let styles = json!({ "styles": [{ "name": "title", "font_size": 30 }] });
        let style = client.call("set_text_styles", styles).unwrap()[0]["id"].clone();
        let text = json!({ "kind": "text", "props": { "fill": card, "text_style": style } });
        let text = client.call("create_layers", json!({ "layers": [text] }));
        let text = text.unwrap()[0]["id"].clone();
        let props = || client.call("get_layers", json!({ "id": text })).unwrap()["props"].clone();

        let rename =
            |id: &Value, name: &str| client.call("rename_token", json!({ "id": id, "name": name }));
        rename(card, "surface/card").unwrap();
        rename(&style, "headline").unwrap();
        assert!(rename(card, "line").unwrap_err().contains("already exists"));
        assert!(
            rename(&json!("v99"), "a")
                .unwrap_err()
                .contains("no variable")
        );
        let names = client.call("list_variables", json!({})).unwrap();
        assert!(names.to_string().contains("surface/card"));
        assert_eq!(props()["fill"], *card);

        let gone = client.call("delete_tokens", json!({ "ids": [card, style] }));
        assert_eq!(gone.unwrap()[0]["layers_that_used_it"], 1);
        assert_eq!(props()["fill"], "#FF0000FF");
        assert_eq!(props()["font_size"], 30.0);
        assert!(props().get("text_style").is_none());
        client.call("undo", json!({})).unwrap();
        assert_eq!(props()["fill"], *card);
        assert_eq!(props()["text_style"], style);
        client
            .call("delete_tokens", json!({ "collections": ["Colors"] }))
            .unwrap();
        let rest = client.call("list_variables", json!({})).unwrap();
        assert_eq!(rest["items"], json!([]));
        assert!(client.call("delete_tokens", json!({})).is_err());

        let last = client.call("delete_page", json!({ "id": "p0" }));
        assert!(last.unwrap_err().contains("last page"));
        let page = client
            .call("create_page", json!({ "name": "Trial" }))
            .unwrap();
        let first = client.call("list_pages", json!({})).unwrap()[0]["id"].clone();
        // The user sees the first one.
        let rest = client.call("delete_page", json!({ "id": first })).unwrap();
        assert_eq!(rest[0]["id"], page["id"]);
        assert_eq!(rest[0]["is_shown"], true);
        client.call("undo", json!({})).unwrap();
        assert_eq!(props()["font_size"], 30.0);
    });
}

#[test]
fn layers_are_found_by_what_they_are() {
    with_server(Editor::new(Document::new()), |client| {
        let [button, label, _, star, _] = button(client);
        let made = json!({ "component": button, "inside": [{ "id": label, "props": { "text": "Pay now" } }] });
        let made = client.call("create_instance", made).unwrap()[0]["id"].clone();
        let find = |wanted: Value| {
            let found = client.call("find_layers", wanted).unwrap();
            found["items"].as_array().unwrap().clone()
        };
        let by_name = find(json!({ "name": "butt" }));
        assert_eq!(by_name.len(), 2);
        assert_eq!(by_name[1]["kind"], "instance");
        let by_text = find(json!({ "text": "pay" }));
        assert_eq!(by_text.len(), 1);
        assert_eq!(by_text[0]["parent"], made);
        assert_eq!(find(json!({ "component": button }))[0]["id"], made);
        assert_eq!(find(json!({ "component": star })).len(), 1);

        let space = json!({ "collection": "Sizes", "variables": [
            { "name": "gap", "kind": "number", "values": { "Mode 1": 12 } } ] });
        let space = client.call("set_variables", space).unwrap()[0]["id"].clone();
        assert!(find(json!({ "variable": space })).is_empty());
        let bind = json!({ "id": button, "property": "gap", "variable": space });
        client.call("bind_variable", bind).unwrap();
        assert_eq!(find(json!({ "variable": space }))[0]["id"], button);
        assert!(client.call("find_layers", json!({})).is_err());
    });
}

/// A row with a star and a heart that have the same drawing inside. Answers with the IDs of
/// the row, the two instances in it, the drawing, and another icon with its drawing.
fn row_with_icons(client: &Client) -> [Value; 6] {
    let icon = |name: &str| {
        let line = json!({ "kind": "rectangle", "props": { "name": "Line" } });
        json!({ "kind": "frame", "props": { "name": name }, "children": [line] })
    };
    let layers = json!([icon("Star"), icon("Moon")]);
    let icons = client.call("create_layers", json!({ "layers": layers }));
    let icons = icons.unwrap();
    let ids = json!([{ "id": icons[0]["id"] }, { "id": icons[1]["id"] }]);
    client
        .call("create_components", json!({ "components": ids }))
        .unwrap();
    let star = |name: &str| json!({ "kind": "instance", "component": icons[0]["id"], "props": { "name": name } });
    let row = json!({
        "kind": "frame", "props": { "name": "Row", "layout": "row" },
        "children": [star("First"), star("Second")],
    });
    let row = client.call("create_layers", json!({ "layers": [row] }));
    let row = row.unwrap()[0].clone();
    let component = json!({ "id": row["id"] });
    client.call("create_component", component).unwrap();
    let line = |icon: usize| icons[icon]["children"][0]["id"].clone();
    let [first, second] = [0, 1].map(|index| row["children"][index]["id"].clone());
    [
        row["id"].clone(),
        first,
        second,
        line(0),
        icons[1]["id"].clone(),
        line(1),
    ]
}

#[test]
fn instances_are_a_part_of_new_layers() {
    let mut before = 0;
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let [button, label, icon, _, heart] = button(client);
        for (layer, kind, name) in [(&label, "text", "Label"), (&icon, "component", "Icon")] {
            let new = json!({ "layer": layer, "kind": kind, "name": name });
            client.call("create_property", new).unwrap();
        }
        let page = || client.call("get_layers", json!({ "depth": 9 })).unwrap();
        let old = page();
        before = old["children"].as_array().unwrap().len();
        let create = |layer: Value| client.call("create_layers", json!({ "layers": [layer] }));
        let instance = json!({
            "kind": "instance", "component": button,
            "props": { "name": "Send", "width_mode": "fill" },
            "values": { "Label": "Send", "Icon": heart },
            "inside": [{ "id": label, "props": { "font_size": 20 } }],
        });
        for (layer, reason) in [
            (json!({ "kind": "instance" }), "needs the ID"),
            (
                json!({ "kind": "instance", "component": label }),
                "list_components",
            ),
            (json!({ "kind": "frame", "component": button }), "only for"),
            (
                json!({ "kind": "frame", "values": { "Label": "A" } }),
                "only for",
            ),
            (
                json!({ "kind": "instance", "component": button, "children": [{ "kind": "text" }] }),
                "children",
            ),
            (
                json!({ "kind": "instance", "component": button, "values": { "Size": "L" } }),
                "no variant",
            ),
            (
                json!({ "kind": "instance", "component": button, "props": { "font_size": 9 } }),
                "only for texts",
            ),
        ] {
            let error = create(json!({ "kind": "frame", "children": [layer] })).unwrap_err();
            assert!(error.contains(reason), "{error}");
            assert!(error.contains("Nothing was created"), "{error}");
        }
        // A component must not show itself.
        let inside =
            json!({ "parent": button, "layers": [{ "kind": "instance", "component": button }] });
        client.call("create_layers", inside).unwrap_err();
        assert_eq!(page(), old);

        let text = json!({ "kind": "text", "props": { "text": "Title" } });
        let card = json!({
            "kind": "frame", "children": [text, instance],
            "props": { "layout": "column", "width": 300, "padding": [10, 10, 10, 10] },
        });
        let made = create(card).unwrap();
        let inner = &made[0]["children"][1];
        assert_eq!(inner["box"][2], 280.0);
        let read = client.call("get_layers", json!({ "id": inner["id"] }));
        let read = read.unwrap();
        assert_eq!(read["component"], button);
        assert_eq!(read["values"], json!({ "Label": "Send", "Icon": heart }));
        assert_eq!(read["children"][0]["props"]["font_size"], 20.0);

        // Directly on the page, with a place.
        let instance =
            json!({ "kind": "instance", "component": button, "props": { "x": 40, "y": 60 } });
        let made = create(instance).unwrap();
        assert_eq!(made[0]["box"][0], 40.0);
        assert_eq!(made[0]["box"][1], 60.0);
    });
    // Each request is one step.
    assert!(editor.undo_for_agent() && editor.undo_for_agent());
    assert_eq!(
        editor.document().pages()[0].children.len(),
        before,
        "the card and the button are gone"
    );
}

#[test]
fn layers_of_an_icon_in_an_instance_can_be_changed() {
    with_server(Editor::new(Document::new()), |client| {
        let [row, first, second, line, moon, moon_line] = row_with_icons(client);
        let create = |id: &str| {
            let inside = json!([{ "id": id, "props": { "fill": "#FF0000" } }]);
            let new = json!({ "component": row, "inside": inside, "depth": 3 });
            client.call("create_instance", new)
        };
        let fills = |made: &Value| {
            let read = json!({ "id": made[0]["id"], "depth": 3 });
            let read = client.call("get_layers", read).unwrap();
            [0, 1].map(|icon| {
                read["children"][icon]["children"][0]["props"]["fill"].clone() == "#FF0000FF"
            })
        };
        let [first, second, line] = [&first, &second, &line].map(|id| id.as_str().unwrap());
        // Both icons have this layer.
        let error = create(line).unwrap_err();
        assert!(error.contains("2 times"), "{error}");
        assert!(error.contains(&format!("{first}/{line}")), "{error}");
        let made = create(&format!("{first}/{line}")).unwrap();
        assert_eq!(fills(&made), [true, false]);
        let made = create(&format!("{second}/{line}")).unwrap();
        assert_eq!(fills(&made), [false, true]);
        for wrong in ["", "/", "x/1", &format!("{line}/{first}")] {
            create(wrong).unwrap_err();
        }

        // With only one of them, its ID is enough. An exchanged icon has its own layers.
        let icon = json!({ "layer": second, "kind": "component", "name": "Icon" });
        client.call("create_property", icon).unwrap();
        for id in [line, moon_line.as_str().unwrap()] {
            let instance = json!({
                "kind": "instance", "component": row, "values": { "Icon": moon },
                "inside": [{ "id": id, "props": { "fill": "#FF0000" } }],
            });
            let made = client.call("create_layers", json!({ "layers": [instance] }));
            assert_eq!(fills(&made.unwrap()), [id == line, id != line]);
        }
    });
}

#[test]
fn components_and_properties_are_made_as_lists() {
    with_server(Editor::new(Document::new()), |client| {
        let page = || client.call("get_layers", json!({ "depth": 9 })).unwrap();
        let ids = ["A", "B"].map(|name| frame(client, name));
        let old = page();
        let create = |ids: &[&Value]| {
            let all: Vec<_> = ids.iter().map(|id| json!({ "id": id })).collect();
            client.call("create_components", json!({ "components": all }))
        };
        let [a, b] = &ids;
        for wrong in [&[a, a][..], &[a, &json!("999")], &[]] {
            create(wrong).unwrap_err();
        }
        assert_eq!(page(), old);
        assert_eq!(create(&[a, b]).unwrap().as_array().unwrap().len(), 2);
        client.call("undo", json!({})).unwrap();
        assert_eq!(page(), old);

        let [button, label, icon, _, _] = button(client);
        let old = page();
        let property = |layer: &Value, kind: &str, name: &str| json!({ "layer": layer, "kind": kind, "name": name });
        let create = |all: Value| client.call("create_properties", json!({ "properties": all }));
        // The last one is wrong, so none is made. It depends on the first one.
        let wrong = json!([
            property(&label, "text", "Label"),
            property(&icon, "visible", "Label")
        ]);
        let error = create(wrong).unwrap_err();
        assert!(error.contains("Property 2"), "{error}");
        create(json!([])).unwrap_err();
        let twice = json!([property(&label, "text", "A"), property(&label, "text", "B")]);
        create(twice).unwrap_err();
        assert_eq!(page(), old);

        // Two of them belong to the same layer.
        let all = json!([
            property(&label, "text", "Label"),
            property(&icon, "component", "Icon"),
            property(&icon, "visible", "Show icon"),
        ]);
        let made = create(all).unwrap();
        assert_eq!(made[2]["name"], "Show icon");
        let list = || {
            client
                .call("list_components", json!({}))
                .unwrap()
                .to_string()
        };
        assert!(list().contains("Show icon"));
        // One step takes back all of them, and nothing else.
        client.call("undo", json!({})).unwrap();
        assert_eq!(page(), old);
        assert!(!list().contains("Show icon") && !list().contains("Label\""));
        let read = client.call("get_layers", json!({ "id": button }));
        assert_eq!(read.unwrap()["kind"], "component");
    });
}

#[test]
fn several_variables_are_bound_in_one_step() {
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let new = json!({ "collection": "Sizes", "variables": [
            { "name": "sm", "kind": "number", "values": { "Mode 1": 14 } },
            { "name": "lg", "kind": "number", "values": { "Mode 1": 18 } },
            { "name": "radius", "kind": "number", "values": { "Mode 1": 8 } },
        ]});
        let created = client.call("set_variables", new).unwrap();
        let [sm, lg, radius] = [0, 1, 2].map(|index| created[index]["id"].clone());
        let card = frame(client, "Card");
        let label =
            client.call("get_layers", json!({ "id": card })).unwrap()["children"][0]["id"].clone();
        let other = frame(client, "Other");
        let other_label =
            client.call("get_layers", json!({ "id": other })).unwrap()["children"][0]["id"].clone();

        // One wrong entry leaves everything unchanged.
        let wrong = json!({ "bindings": [
            { "id": label, "property": "font_size", "variable": sm },
            { "id": card, "property": "font_size", "variable": sm },
        ]});
        let error = client.call("bind_variables", wrong).unwrap_err();
        assert!(error.contains("Nothing was changed"), "{error}");
        assert_eq!(
            client
                .call("get_layers", json!({ "id": label }))
                .unwrap()
                .get("bindings"),
            None
        );

        let batch = json!({ "bindings": [
            { "id": label, "property": "font_size", "variable": sm },
            { "id": other_label, "property": "font_size", "variable": lg },
            { "id": card, "property": "radius", "variable": radius },
            { "id": card, "property": "padding", "variable": radius },
        ]});
        let bound = client.call("bind_variables", batch).unwrap();
        assert_eq!(bound.as_array().unwrap().len(), 3);
        let read = |id: &Value| client.call("get_layers", json!({ "id": id })).unwrap();
        assert_eq!(read(&label)["bindings"], json!({ "font_size": sm }));
        assert_eq!(read(&other_label)["bindings"], json!({ "font_size": lg }));
        assert_eq!(
            read(&card)["bindings"],
            json!({ "padding": radius, "radius": radius })
        );
    });
    // One undo takes back the whole batch.
    editor.run(Command::Undo);
    assert!(
        editor
            .document()
            .nodes()
            .all(|(_, node)| node.bindings.is_empty())
    );
}
