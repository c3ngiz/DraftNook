//! The short answers and texts of `/mcp/agent`. They must not say less than the long ones.
#![allow(clippy::unwrap_used)]

mod common;

use std::collections::BTreeSet;

use common::{Client, with_server};
use draftnook_doc::Document;
use draftnook_editor::Editor;
use serde_json::{Value, json};

const AGENT: &str = "/mcp/agent";

fn agent(client: &Client, tool: &str, arguments: Value) -> Value {
    let answer = client.call_at(AGENT, tool, arguments);
    answer.unwrap_or_else(|error| panic!("{tool}: {error}"))
}

fn blank(test: impl FnOnce(&Client) + Send) {
    with_server(Editor::new(Document::new()), test);
}

/// What `create_layers` needs for the same layer.
fn as_new(layer: &Value) -> Value {
    let children = layer["children"].as_array().into_iter().flatten();
    json!({
        "kind": layer["kind"],
        "props": layer["props"],
        "children": children.map(as_new).collect::<Vec<_>>(),
    })
}

fn without_ids(mut layer: Value) -> Value {
    layer.as_object_mut().unwrap().remove("id");
    if let Some(children) = layer.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            *child = without_ids(child.take());
        }
    }
    layer
}

#[test]
fn what_is_left_out_is_what_a_new_layer_has() {
    blank(|client| {
        let text = |text: &str, props: Value| {
            let mut props = props;
            props["text"] = text.into();
            json!({ "kind": "text", "props": props })
        };
        let layers = json!([
            { "kind": "frame", "props": {
                "name": "Card", "x": 12, "layout": "column", "gap": 8, "fill": "#132E45",
                "stroke": "#13204580", "padding": [8, 8.5, 8, 8],
            }, "children": [
                text("Hugs", json!({})),
                text("Named", json!({ "name": "Title", "font_weight": 700, "font_size": 20.5 })),
                text("Has a width and continues below", json!({ "width": 80 })),
                text("Has both", json!({ "width": 80, "height": 90 })),
                text("Fills", json!({ "width_mode": "fill" })),
            ] },
            { "kind": "frame", "props": { "name": "Open", "clip": false, "width": 300, "height": 40 } },
            { "kind": "frame", "props": { "name": "Wide", "layout": "row", "width": 300, "y": 90 } },
            { "kind": "ellipse", "props": { "fill": { "gradient": "linear", "stops": [
                { "at": 0, "color": "#FF562C" }, { "at": 1, "color": "#10775800" },
            ] } } },
            { "kind": "group", "props": { "name": "Both" }, "children": [{ "kind": "rectangle" }] },
        ]);
        let made = agent(
            client,
            "create_layers",
            json!({ "layers": layers, "depth": 0 }),
        );
        for id in made["ids"].as_array().unwrap() {
            let read = agent(client, "get_layers", json!({ "id": id, "depth": 9 }));
            let copy = json!({ "layers": [as_new(&read)], "depth": 0 });
            let copy = agent(client, "create_layers", copy)["ids"][0].clone();
            // The other endpoint shows everything.
            let [old, new] = [id, &copy].map(|id| {
                let layer = client.call("get_layers", json!({ "id": id, "depth": 9 }));
                without_ids(layer.unwrap())
            });
            assert_eq!(old, new, "{read}");
        }

        let card = agent(client, "get_layers", json!({ "id": made["ids"][0] }));
        assert_eq!(card["props"]["fill"], "#132E45");
        assert_eq!(card["props"]["stroke"], "#13204580");
        assert_eq!(card["props"]["padding"], json!([8, 8.5, 8, 8]));
        let first = &card["children"][0];
        let expected = json!({
            "x": 8, "y": 8, "text": "Hugs", "font_size": 16, "fill": "#1F1D1A",
        });
        assert_eq!(first["props"], expected);
        assert!(first["size"][0].as_f64().unwrap() > 0.0);
        let [named, wraps, fixed] = [1, 2, 3].map(|index| &card["children"][index]);
        assert_eq!(named["props"]["name"], "Title");
        assert_eq!(
            (&wraps["props"]["width"], &wraps["size"][0]),
            (&json!(80), &json!(80))
        );
        assert!(wraps["props"].get("height").is_none());
        assert!(fixed.get("size").is_none());
        // One can still ask for everything.
        let [short, long] = [
            agent(
                client,
                "get_layers",
                json!({ "id": made["ids"][0], "compact": false }),
            ),
            client
                .call("get_layers", json!({ "id": made["ids"][0] }))
                .unwrap(),
        ];
        assert_eq!(short, long);
    });
}

/// A button with a label, next to a screen.
fn button(client: &Client) -> (Value, Value) {
    let layers = json!([
        { "kind": "frame", "props": { "name": "Button", "layout": "row" }, "children": [
            { "kind": "text", "props": { "text": "Save" } },
        ] },
        { "kind": "frame", "props": { "name": "Home", "x": 500, "width": 400, "height": 300 } },
    ]);
    let ids = agent(client, "create_layers", json!({ "layers": layers }))["ids"].clone();
    (ids[0].clone(), ids[2].clone())
}

#[test]
fn changes_answer_with_ids() {
    blank(|client| {
        let (button, home) = button(client);
        let ids = |id: &Value| json!({ "ids": [id] });
        let new = json!({ "components": [{ "id": button }] });
        assert_eq!(agent(client, "create_components", new), ids(&button));

        let new = json!({ "instances": [{ "component": button, "parent": home }] });
        let made = agent(client, "create_instances", new.clone());
        assert_eq!(made["ids"].as_array().unwrap().len(), 1);
        assert_eq!(
            client.call("create_instances", new).unwrap()[0]["name"],
            "Button"
        );
        // The layers inside are there for those who ask.
        let new = json!({ "component": button, "parent": home, "depth": 1 });
        let made = agent(client, "create_instance", new);
        assert_eq!(made[0]["children"][0]["name"], "Save");

        let link = json!({ "id": made[0]["id"], "interactions": [
            { "trigger": "click", "actions": [{ "action": "navigate", "target": home }] },
        ] });
        assert_eq!(
            agent(client, "set_interactions", link.clone()),
            ids(&made[0]["id"])
        );
        let read = client.call("set_interactions", link).unwrap();
        assert_eq!(read["interactions"][0]["trigger"], "click");

        let theme = json!({ "collection": "Theme", "modes": ["Light", "Dark"] });
        agent(client, "set_variables", theme);
        let dark = json!({ "id": home, "collection": "Theme", "mode": "Dark" });
        assert_eq!(agent(client, "set_mode", dark.clone()), ids(&home));
        assert_eq!(client.call("set_mode", dark).unwrap()[0]["name"], "Home");
    });
}

#[test]
fn a_copy_tells_how_far_its_ids_are() {
    blank(|client| {
        let row = |name: &str| {
            json!({ "kind": "frame", "props": { "name": name }, "children": [
                { "kind": "rectangle" }, { "kind": "ellipse" },
            ] })
        };
        let made = agent(client, "create_layers", json!({ "layers": [row("Row")] }));
        let id = made["ids"][0].clone();
        let number = |id: &Value| id.as_str().unwrap().parse::<i64>().unwrap();
        let copy = agent(client, "duplicate_layers", json!({ "ids": [id], "y": 200 }))[0].clone();
        let offset = copy["inside_offset"].as_i64().unwrap();
        assert_eq!(copy.get("inside"), None);
        assert_eq!(copy["box"][1], 200);
        let read = agent(client, "get_layers", json!({ "id": copy["id"] }));
        for (index, kind) in ["rectangle", "ellipse"].into_iter().enumerate() {
            let layer = &read["children"][index];
            assert_eq!(
                number(&layer["id"]),
                number(&made["ids"][index + 1]) + offset
            );
            assert_eq!(layer["kind"], kind);
        }

        // With a gap between the old IDs, they are listed.
        let late = json!({ "layers": [{ "kind": "star" }], "parent": id });
        let star = agent(client, "create_layers", late)["ids"][0].clone();
        for ids in [&id, &json!("p0")] {
            let copy = agent(client, "duplicate_layers", json!({ "ids": [ids] }))[0].clone();
            assert_eq!(copy.get("inside_offset"), None);
            let star = &copy["inside"][star.as_str().unwrap()];
            let read = agent(client, "get_layers", json!({ "id": star }));
            assert_eq!(read["kind"], "star");
        }
    });
}

#[test]
fn colors_without_a_variable_are_counted() {
    blank(|client| {
        let colors = json!({ "collection": "Colors", "variables": [
            { "name": "ink", "kind": "color", "values": { "Mode 1": "#112233" } },
        ] });
        agent(client, "set_variables", colors);
        let layers = json!({ "layers": [
            { "kind": "rectangle", "props": { "fill": "#FF0000" } },
            { "kind": "rectangle", "props": { "fill": "#00FF00" } },
            { "kind": "rectangle", "props": { "fill": "#00FF00" } },
        ] });
        agent(client, "create_layers", layers);
        let found = agent(client, "check_design", json!({}));
        let count = json!({ "problem": "color_without_variable", "colors": 2 });
        assert_eq!(found["items"], json!([count]));
        let all = agent(client, "check_design", json!({ "colors": true }));
        assert_eq!(all["items"].as_array().unwrap().len(), 2);
        assert_eq!(all["items"][0]["color"], "#00FF00");
        let full = client.call("check_design", json!({})).unwrap();
        assert_eq!(full["items"][0]["count"], 2);
        assert_eq!(
            client
                .call("check_design", json!({ "colors": false }))
                .unwrap(),
            found
        );
    });
}

#[test]
fn a_picture_is_only_large_if_someone_asks() {
    blank(|client| {
        let screen = |name: &str, width: u32, height: u32| {
            let props =
                json!({ "name": name, "width": width, "height": height, "fill": "#FFFFFF" });
            json!({ "kind": "frame", "props": props })
        };
        let layers = json!({ "layers": [screen("Large", 1440, 1024), screen("Small", 300, 200)] });
        let ids = agent(client, "create_layers", layers)["ids"].clone();
        let scale = |new: Value| {
            let picture = client.call_at(AGENT, "get_screenshot", new).unwrap();
            picture["about"]["scale"].as_f64().unwrap()
        };
        let large = scale(json!({ "id": ids[0] }));
        let pixels = 1440.0 * 1024.0 * large * large;
        assert!((480_000.0..=510_000.0).contains(&pixels), "{large}");
        assert_eq!(scale(json!({ "id": ids[0], "scale": 1 })), 1.0);
        assert_eq!(
            scale(json!({ "id": ids[0], "area": [0, 0, 400, 300] })),
            1.0
        );
        assert_eq!(scale(json!({ "id": ids[1] })), 1.0);
        let wrong = client.call_at(AGENT, "get_screenshot", json!({ "scale": 0 }));
        assert!(wrong.unwrap_err().contains("scale"));
    });
}

/// The names of all fields and options that lead from this schema, without those that refer to
/// another text: `props`, and layers inside of layers.
fn words(schema: &Value, defs: &Value, found: &mut BTreeSet<String>) {
    match schema {
        Value::Array(items) => items.iter().for_each(|item| words(item, defs, found)),
        Value::Object(fields) => {
            for (key, value) in fields {
                match (key.as_str(), value) {
                    ("$ref", Value::String(path)) => {
                        words(&defs[path.trim_start_matches("#/$defs/")], defs, found);
                    }
                    ("properties", Value::Object(fields)) => {
                        for (name, field) in fields {
                            found.insert(name.clone());
                            if !matches!(name.as_str(), "props" | "inside" | "children") {
                                words(field, defs, found);
                            }
                        }
                    }
                    ("const", Value::String(option)) => _ = found.insert(option.clone()),
                    ("enum", Value::Array(options)) => {
                        let options = options.iter().filter_map(Value::as_str);
                        found.extend(options.map(str::to_owned));
                    }
                    ("description" | "default", _) => {}
                    _ => words(value, defs, found),
                }
            }
        }
        _ => {}
    }
}

/// Otherwise, an agent has to guess, or to pay for `describe_tool`.
#[test]
fn the_short_texts_name_every_nested_field() {
    blank(|client| {
        let list = |path: &str| {
            let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
            let answer = client.post_to(path, &client.headers(), body.to_string().as_bytes());
            let answer: Value = serde_json::from_str(&answer.body).unwrap();
            answer["result"]["tools"].as_array().unwrap().clone()
        };
        let [full, short] = ["/mcp", AGENT].map(list);
        let find = |tools: &[Value], name: &str| {
            let mut tools = tools.iter();
            tools.find(|tool| tool["name"] == name).unwrap().clone()
        };
        let scene = find(&short, "create_scene")["description"].to_string();
        for tool in &full {
            let name = tool["name"].as_str().unwrap();
            if name == "create_scene" {
                continue;
            }
            let schema = &tool["inputSchema"];
            let brief = find(&short, name);
            let fields = schema["properties"].as_object().into_iter().flatten();
            for (field, full) in fields {
                let shown = &brief["inputSchema"]["properties"][field];
                assert!(shown["type"].is_string(), "{name}.{field}: {shown}");
                let mut wanted = BTreeSet::new();
                if field != "props" {
                    words(full, &schema["$defs"], &mut wanted);
                }
                let mut said = shown.to_string();
                for other in ["bind_variable", "create_instance", "create_property"] {
                    if said.contains(&format!("as in {other}")) {
                        said += &find(&short, other).to_string();
                    }
                }
                if name == "create_layers" {
                    said += &scene;
                }
                for word in wanted {
                    assert!(said.contains(&word), "{name}.{field}: {word} is missing");
                }
            }
        }
        let layers = find(&full, "create_layers");
        let props = layers["inputSchema"]["$defs"]["Props"]["properties"].as_object();
        let props = props.unwrap();
        assert!(props.len() > 50);
        for prop in props.keys() {
            assert!(
                scene.contains(prop.as_str()),
                "create_scene: {prop} is missing"
            );
        }
        // Some clients cut longer ones.
        for tool in &short {
            assert!(
                tool["inputSchema"].to_string().len() < 5000,
                "{}",
                tool["name"]
            );
        }
    });
}
