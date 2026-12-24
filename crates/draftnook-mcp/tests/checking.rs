//! Charts from numbers, and the search for mistakes.
#![allow(clippy::unwrap_used)]

mod common;

use common::{Client, with_server};
use draftnook_doc::Document;
use draftnook_editor::Editor;
use serde_json::{Value, json};

fn create(client: &Client, layer: Value) -> Value {
    let made = client.call("create_layers", json!({ "layers": [layer] }));
    made.unwrap()[0].clone()
}

#[test]
fn typical_mistakes_are_found() {
    with_server(Editor::new(Document::new()), |client| {
        let problems = |id: &Value| {
            let found = client.call("check_design", json!({ "id": id })).unwrap();
            let found = found["items"].as_array().unwrap().clone();
            let kinds: Vec<_> = found
                .iter()
                .map(|all| all["problem"].as_str().unwrap().to_owned())
                .collect();
            (kinds, found)
        };
        let text = |props: Value| json!({ "kind": "text", "props": props });
        let card = |children: Value| {
            let props = json!({ "width": 200, "height": 100, "fill": "#FFFFFF" });
            create(
                client,
                json!({ "kind": "frame", "props": props, "children": children }),
            )
        };
        let good = card(json!([text(json!({ "text": "Fine" }))]));
        assert!(problems(&good["id"]).0.is_empty());

        let long = "A text that is much too long for so little space";
        let bad = card(json!([
            text(json!({ "text": "Pale", "fill": "#DDDDDD" })),
            text(json!({ "text": "Outside", "x": 180, "y": 50 })),
            text(json!({ "text": long, "width": 80, "height": 20 })),
            text(json!({ "text": "Hidden", "x": 500, "visible": false })),
        ]));
        let (kinds, found) = problems(&bad["id"]);
        assert_eq!(
            kinds,
            ["low_contrast", "text_cut_off", "text_too_long"],
            "{found:?}"
        );
        assert_eq!(found[0]["id"], bad["children"][0]["id"]);
        assert_eq!(found[1]["by"], bad["id"]);

        // What can be scrolled can be read.
        let updates = json!([{ "id": bad["id"], "props": { "scroll": "horizontal" } }]);
        client
            .call("update_layers", json!({ "updates": updates }))
            .unwrap();
        assert!(!problems(&bad["id"]).0.contains(&"text_cut_off".to_owned()));

        let colors = json!({ "collection": "Colors", "variables": [
            { "name": "card", "kind": "color", "values": { "Mode 1": "#FFFFFF" } } ] });
        let color = client.call("set_variables", colors).unwrap()[0]["id"].clone();
        let (kinds, found) = problems(&good["id"]);
        assert_eq!(kinds, ["color_without_variable"; 2], "{found:?}");
        let updates = [&good, &good["children"][0]]
            .map(|layer| json!({ "id": layer["id"], "props": { "fill": color } }));
        client
            .call("update_layers", json!({ "updates": updates }))
            .unwrap();
        assert_eq!(problems(&good["id"]).0, ["low_contrast"]);

        let target = card(json!([]));
        let link = json!({ "id": good["id"], "interactions": [{ "trigger": "click",
            "actions": [{ "action": "navigate", "target": target["id"] }] }] });
        client.call("set_interactions", link).unwrap();
        assert_eq!(problems(&good["id"]).0.len(), 1);
        client
            .call("delete_layers", json!({ "ids": [target["id"]] }))
            .unwrap();
        assert!(
            problems(&good["id"])
                .0
                .contains(&"link_without_target".to_owned())
        );
        // The whole page.
        assert!(client.call("check_design", json!({})).is_ok());
    });
}

fn chart(client: &Client, kind: &str, more: Value) -> Result<Value, String> {
    let mut new = json!({ "kind": kind, "color": "#0A7D70", "width": 100, "height": 50 });
    let all = new.as_object_mut().unwrap();
    all.extend(more.as_object().unwrap().clone());
    Ok(client.call("create_chart", new)?[0].clone())
}

#[test]
fn numbers_become_charts() {
    with_server(Editor::new(Document::new()), |client| {
        let id = &chart(client, "line", json!({ "values": [1, 2] })).unwrap()["id"];
        let shown = client.call("get_layers", json!({ "id": id })).unwrap();
        assert_eq!(shown["props"]["clip"], false);
        // The box shows that the smooth line stays between its values.
        let line = chart(
            client,
            "line",
            json!({ "values": [10, 20, 15], "smooth": true }),
        );
        assert_eq!(
            line.unwrap()["children"][0]["box"],
            json!([0.0, 0.0, 100.0, 50.0])
        );
        let area = chart(client, "area", json!({ "values": [10, 20], "max": 40 })).unwrap();
        assert_eq!(area["children"][0]["box"], json!([0.0, 25.0, 100.0, 25.0]));
        assert_eq!(area["children"][1]["name"], "Line");

        let bars = chart(client, "bars", json!({ "values": [10, -10, 5] })).unwrap();
        let shown = || {
            client
                .call("get_layers", json!({ "id": bars["id"] }))
                .unwrap()
        };
        let places = || {
            let shown = shown();
            let bars = shown["children"].as_array().unwrap().clone();
            let place = |bar: &Value| ["y", "height"].map(|name| bar["props"][name].clone());
            bars.iter().map(place).collect::<Vec<_>>()
        };
        assert_eq!(places(), [[0.0, 25.0], [25.0, 25.0], [12.5, 12.5]]);
        let last = shown()["children"][2]["props"].clone();
        let end = last["x"].as_f64().unwrap() + last["width"].as_f64().unwrap();
        assert!((end - 100.0).abs() < 0.02, "{end}");
        let updates = json!([{ "id": bars["id"], "props": { "height": 100 } }]);
        client
            .call("update_layers", json!({ "updates": updates }))
            .unwrap();
        assert_eq!(places()[1], [50.0, 50.0]);

        // The same number again and again is a flat line, and no error.
        chart(
            client,
            "line",
            json!({ "values": [5, 5, 5], "smooth": true }),
        )
        .unwrap();
        for (kind, wrong, reason) in [
            ("line", json!({ "values": [1] }), "needs 2"),
            ("bars", json!({ "values": [] }), "needs 1"),
            (
                "line",
                json!({ "values": [1, 9], "max": 5 }),
                "between them",
            ),
            (
                "line",
                json!({ "values": [1, 9], "min": 20, "max": 5 }),
                "between them",
            ),
            (
                "line",
                json!({ "values": [1, 9], "width": 0 }),
                "larger than 0",
            ),
            ("line", json!({ "values": [1e308, -1e308] }), "between them"),
            (
                "line",
                json!({ "values": [1, 9], "color": "none" }),
                "needs one",
            ),
        ] {
            let error = chart(client, kind, wrong).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    });
}
