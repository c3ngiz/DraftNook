//! Every property and every interaction, once with the single tools and once with a script.
//! Both must give the same layer, and so must the line that `look` writes about it.
#![allow(clippy::unwrap_used)]

mod common;

use std::collections::BTreeMap;

use common::{Client, with_server};
use draftnook_doc::Document;
use draftnook_editor::Editor;
use serde_json::{Value, json};

/// A layer without what is different in each one.
fn look_of(client: &Client, id: &str) -> Value {
    fn clean(layer: &mut Value) {
        let fields = layer.as_object_mut().unwrap();
        fields.remove("id");
        if let Some(props) = fields.get_mut("props").and_then(Value::as_object_mut) {
            props.remove("name");
        }
        if let Some(children) = fields.get_mut("children").and_then(Value::as_array_mut) {
            children.iter_mut().for_each(clean);
        }
    }
    let mut layer = client.layer(id);
    clean(&mut layer);
    layer
}

fn call(client: &Client, tool: &str, arguments: Value) -> Value {
    let answer = client.call(tool, arguments);
    answer.unwrap_or_else(|error| panic!("{tool}: {error}"))
}

/// The IDs of all new layers.
fn create(client: &Client, layers: Value) -> Vec<String> {
    let new = json!({ "layers": layers, "ids_only": true });
    let ids = call(client, "create_layers", new)["ids"].take();
    serde_json::from_value(ids).unwrap()
}

/// Variables with the names from the lists, and their IDs.
fn variables(client: &Client) -> BTreeMap<String, String> {
    let both = |light: Value, dark: Value| json!({ "Light": light, "Dark": dark });
    let new = json!({ "collection": "T", "modes": ["Light", "Dark"], "variables": [
        { "name": "ink", "kind": "color", "values": both("#132E45".into(), "#FFFFFF".into()) },
        { "name": "n8", "kind": "number", "values": both(8.into(), 8.into()) },
        { "name": "say", "kind": "text", "values": both("Hi".into(), "Ho".into()) },
        { "name": "on", "kind": "boolean", "values": both(true.into(), true.into()) },
    ] });
    let made = call(client, "set_variables", new);
    let made = made.as_array().unwrap().iter();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    made.map(|made| (text(&made["name"]), text(&made["id"])))
        .collect()
}

/// One JSON value for each line. `$ink` stands for the ID of the variable.
fn list(lines: &str, ids: &BTreeMap<String, String>) -> Vec<Value> {
    let read = |line: &str| {
        let mut line = line.to_owned();
        for (name, id) in ids {
            line = line.replace(&format!("\"${name}\""), &format!("\"{id}\""));
        }
        serde_json::from_str(&line).unwrap()
    };
    lines.lines().map(read).collect()
}

#[test]
fn every_property_is_the_same() {
    with_server(Editor::new(Document::new()), |client| {
        let ids = variables(client);
        for case in list(include_str!("script/props.jsonl"), &ids) {
            let (kind, words) = (case[0].as_str().unwrap(), case[2].as_str().unwrap());
            let is_text = kind == "text";
            let first = if is_text { "text" } else { "name" };
            // On a new layer.
            let mut props = case[1].clone();
            props[first] = "Hi there".into();
            let native = create(client, json!([{ "kind": kind, "props": props }]));
            let new = client.edit(&format!("{kind} {words} : Hi there")).made();
            let expected = look_of(client, &native[0]);
            assert_eq!(look_of(client, &new[0]), expected, "create {words}");

            // From its own line. A font that is missing is measured again, and that moves a
            // text in the center.
            let line = client.look(&format!("tree {}", new[0]));
            let line = line.split_once(' ').unwrap().1;
            let again = client.edit(line).made();
            let [mut shown, mut expected] = [&again[0], &new[0]].map(|id| look_of(client, id));
            if words.contains("No Such Font") {
                shown["props"]["x"] = 0.into();
                expected["props"]["x"] = 0.into();
            }
            assert_eq!(shown, expected, "read {line}");

            // On an old layer. A locked one refuses that.
            if props["locked"] == true {
                continue;
            }
            let plain = json!({ "kind": kind, "props": { first: "Hi there" } });
            let old = create(client, json!([plain, plain]));
            let updates = json!([{ "id": old[0], "props": case[1] }]);
            call(client, "update_layers", json!({ "updates": updates }));
            client.edit(&format!("{} {words}", old[1]));
            let [native, script] = [&old[0], &old[1]].map(|id| look_of(client, id));
            assert_eq!(script, native, "change {words}");
        }
    });
}

#[test]
fn layers_in_a_layout_are_the_same() {
    with_server(Editor::new(Document::new()), |client| {
        let first = json!({
            "name": "a", "cell": [1, 0, 1, 1], "width_mode": "fill", "min_height": 20,
            "max_height": 60,
        });
        let second = json!({
            "name": "b", "absolute": true, "x": 7, "y": 8, "min_width": 10, "max_width": 90,
        });
        let native = create(
            client,
            json!([{
                "kind": "frame",
                "props": { "name": "P", "layout": "grid", "columns": 2, "width": 300, "height": 200 },
                "children": [
                    { "kind": "rectangle", "props": first },
                    { "kind": "rectangle", "props": second },
                ],
            }]),
        );
        let script = "frame 300x200 layout=grid columns=2 : P\n \
                      rect cell=1,0,1,1 w=fill min_height=20 max_height=60 : a\n \
                      rect absolute 7,8 min_width=10 max_width=90 : b";
        let new = client.edit(script).made();
        assert_eq!(look_of(client, &new[0]), look_of(client, &native[0]));
    });
}

#[test]
fn every_property_follows_variables_and_stops_again() {
    const PROPERTIES: [&str; 18] = [
        "width",
        "height",
        "gap",
        "padding",
        "padding_top",
        "padding_right",
        "padding_bottom",
        "padding_left",
        "radius",
        "top_left_radius",
        "top_right_radius",
        "bottom_right_radius",
        "bottom_left_radius",
        "stroke_width",
        "opacity",
        "font_size",
        "text",
        "visible",
    ];
    with_server(Editor::new(Document::new()), |client| {
        let ids = variables(client);
        for property in PROPERTIES {
            let is_text = matches!(property, "font_size" | "text");
            let layer = match is_text {
                true => json!({ "kind": "text", "props": { "text": "t" } }),
                false => json!({ "kind": "frame", "props": {
                    "name": "B", "layout": "row", "width": 90, "height": 40, "stroke": "#000000",
                } }),
            };
            let variable = match property {
                "text" => "say",
                "visible" => "on",
                _ => "n8",
            };
            let layers = create(client, json!([layer, layer]));
            let bind = |variable: Option<&String>| {
                let new = json!({ "id": layers[0], "property": property, "variable": variable });
                call(client, "bind_variable", new);
            };
            let compare = |script: &str| {
                client.edit(&format!("{} {script}", layers[1]));
                let [native, script] = [&layers[0], &layers[1]].map(|id| look_of(client, id));
                assert_eq!(script, native, "{property}");
                script
            };
            bind(Some(&ids[variable]));
            let bound = compare(&format!("{property}=${variable}"));
            assert_eq!(bound["bindings"][property], ids[variable].as_str());
            bind(None);
            let free = compare(&format!("{property}=none"));
            assert!(free["bindings"].is_null());
        }
    });
}

#[test]
fn every_interaction_is_the_same() {
    with_server(Editor::new(Document::new()), |client| {
        let ids = variables(client);
        let part = |name: &str| json!({ "kind": "rectangle", "props": { "name": name } });
        let screen = |name: &str| {
            json!({
                "kind": "frame",
                "props": { "name": name, "width": 300, "height": 300 },
                "children": [part("a"), part("b")],
            })
        };
        let layers = create(client, json!([screen("One"), screen("Two")]));
        let [_, a, b, target, ..] = &layers[..] else {
            panic!("the layers are missing");
        };
        // One of them scrolls to the other one.
        let actions = |id: &str| {
            let actions = client.layer(id)["interactions"].to_string();
            actions
                .replace(&format!("\"{a}\""), "X")
                .replace(&format!("\"{b}\""), "X")
        };
        let named = |text: &str, other: &str| text.replace("S2", target).replace("R2", other);
        for case in list(include_str!("script/interactions.jsonl"), &ids) {
            let native = named(&case[0].to_string(), b);
            let native: Value = serde_json::from_str(&native).unwrap();
            let native = json!({ "id": a, "interactions": native });
            call(client, "set_interactions", native);
            let words = named(case[1].as_str().unwrap(), a);
            client.edit(&format!("on {b} none\non {b} {words}"));
            assert_eq!(actions(b), actions(a), "{words}");

            let lines = client.look(&format!("tree {b}"));
            let line = lines
                .lines()
                .nth(1)
                .unwrap()
                .trim()
                .strip_prefix("on ")
                .unwrap();
            client.edit(&format!("on {b} none"));
            assert!(client.layer(b)["interactions"].is_null());
            client.edit(&format!("on {b} {line}"));
            assert_eq!(actions(b), actions(a), "read {line}");
        }
    });
}
