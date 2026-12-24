//! Prototypes made by agents.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{Client, with_server};
use draftnook_doc::kurbo::Point;
use draftnook_doc::{Action, Document, Interaction, Op, Prop, Trigger};
use draftnook_editor::{Command, Editor, Player, PlayerEvent};
use serde_json::{Value, json};

/// Three screens of 100 x 100, each with a button in its corner.
fn screens(client: &Client) -> [[Value; 2]; 3] {
    [0, 1, 2].map(|number| {
        let button = json!({ "kind": "frame",
            "props": { "name": "Button", "width": 40, "height": 20 } });
        let screen = json!({ "kind": "frame",
            "props": { "name": format!("Screen {number}"), "x": number * 200, "width": 100, "height": 100 },
            "children": [button] });
        let made = client.call("create_layers", json!({ "layers": [screen], "depth": 1 }));
        let made = &made.unwrap()[0];
        [made["id"].clone(), made["children"][0]["id"].clone()]
    })
}

fn set(client: &Client, id: &Value, interactions: Value) -> Result<Value, String> {
    let new = json!({ "id": id, "interactions": interactions });
    client.call("set_interactions", new)
}

fn go(target: &Value) -> Value {
    json!([{ "trigger": "click", "actions": [{ "action": "navigate", "target": target }] }])
}

#[test]
fn three_screens_can_be_played() {
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let [first, second, third] = screens(client);
        set(client, &first[1], go(&second[0])).unwrap();
        set(client, &second[1], go(&third[0])).unwrap();
        let back = json!([{ "trigger": "click", "actions": [{ "action": "back" }] }]);
        set(client, &third[1], back).unwrap();
        let page = client.call("set_flow", json!({ "screen": first[0], "name": "Start" }));
        let flow = json!([{ "name": "Start", "screen": first[0] }]);
        assert_eq!(page.unwrap()["flows"], flow);
    });
    let document = editor.source().clone();
    let page = &document.pages()[0];
    let screens = page.children.clone();
    assert_eq!(page.flows[0].start, screens[0]);
    let mut player = Player::new(document.clone(), page.id, screens[0], Arc::default()).unwrap();
    for expected in [screens[1], screens[2], screens[1]] {
        player.handle(PlayerEvent::Press(Point::new(10.0, 10.0)));
        player.handle(PlayerEvent::Release(Point::new(10.0, 10.0)));
        assert_eq!(player.screen(), expected);
    }
    editor.run(Command::Undo);
    assert!(editor.source().pages()[0].flows.is_empty());
}

#[test]
fn what_get_layers_shows_can_be_sent_again() {
    with_server(Editor::new(Document::new()), |client| {
        let [first, second, _] = screens(client);
        let read = || {
            let layer = client
                .call("get_layers", json!({ "id": first[1] }))
                .unwrap();
            layer["interactions"].clone()
        };
        let slide = json!({ "kind": "push", "from": "left", "easing": { "spring": 0.5 },
            "duration": 450.0 });
        let sent = json!([
            { "trigger": "key", "key": "Ctrl+K", "actions": [
                { "action": "open_overlay", "target": second[0], "place": "bottom", "dims": false },
                { "action": "swap_overlay", "target": second[0], "transition": slide },
                { "action": "close_overlay" },
            ] },
            { "trigger": "delay", "delay": 800.0, "actions": [
                { "action": "open_link", "url": "https://example.com" },
                { "action": "scroll_to", "target": first[1] },
            ] },
            { "trigger": "mouse_enter", "actions": [
                { "action": "navigate", "target": second[0],
                  "transition": { "kind": "smart", "easing": { "curve": [0.2, 0.0, 0.0, 1.0] } } },
            ] },
        ]);
        set(client, &first[1], sent).unwrap();
        let shown = read();
        assert_eq!(shown[0]["actions"][0]["place"], "bottom");
        assert_eq!(shown[0]["actions"][1]["transition"], slide);
        assert_eq!(shown[1]["delay"], 800.0);
        assert_eq!(shown[2]["actions"][0]["transition"]["duration"], 300.0);
        set(client, &first[1], json!([])).unwrap();
        assert_eq!(read(), Value::Null);
        set(client, &first[1], shown.clone()).unwrap();
        assert_eq!(read(), shown);
    });
}

#[test]
fn mistakes_have_a_reason() {
    let editor = with_server(Editor::new(Document::new()), |client| {
        let [first, second, _] = screens(client);
        let one =
            |trigger: &str, action: Value| json!([{ "trigger": trigger, "actions": [action] }]);
        let link = |url: &str| one("click", json!({ "action": "open_link", "url": url }));
        let back = json!({ "action": "back" });
        let slow = json!({ "action": "navigate", "target": second[0],
            "transition": { "kind": "push", "duration": 1e9 } });
        for (interactions, reason) in [
            (go(&json!("999")), "target"),
            (go(&second[1]), "directly on the same page"),
            (
                one(
                    "click",
                    json!({ "action": "change_to", "target": second[0] }),
                ),
                "variant",
            ),
            (link("javascript:alert(1)"), "https://"),
            (link("file:///C:/Windows/notepad.exe"), "https://"),
            (one("key", back.clone()), "key: needs"),
            (
                json!([{ "trigger": "key", "key": "ctrl+k", "actions": [back] }]),
                "key: needs",
            ),
            (
                json!([{ "trigger": "click", "key": "K", "actions": [back] }]),
                "only for",
            ),
            (one("delay", back.clone()), "delay: is missing"),
            (
                json!([{ "trigger": "delay", "delay": -5, "actions": [back] }]),
                "delay",
            ),
            (one("click", slow), "duration"),
            (
                json!([{ "trigger": "click", "actions": [] }]),
                "at least one",
            ),
            (one("click", json!({ "action": "explode" })), "explode"),
        ] {
            let error = set(client, &first[1], interactions).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
        let flow = |screen: &Value, name: Value| {
            client.call("set_flow", json!({ "screen": screen, "name": name }))
        };
        assert!(
            flow(&first[1], json!("A"))
                .unwrap_err()
                .contains("directly on a page")
        );
        assert!(flow(&first[0], json!("")).unwrap_err().contains("letters"));
        assert!(
            flow(&first[0], Value::Null)
                .unwrap_err()
                .contains("no start")
        );
        flow(&first[0], json!("A")).unwrap();
        assert_eq!(
            flow(&first[0], json!("B")).unwrap()["flows"][0]["name"],
            "B"
        );
        assert!(flow(&first[0], Value::Null).unwrap().get("flows").is_none());
    });
    assert!(
        editor
            .source()
            .nodes()
            .all(|(_, node)| node.interactions.is_empty())
    );
}

/// Only the user can make conditions. An agent must not remove them by accident.
#[test]
fn a_condition_is_not_overwritten() {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    let rect = draftnook_doc::kurbo::Rect::new(0.0, 0.0, 50.0, 50.0);
    let screen = draftnook_doc::Node::frame(draftnook_doc::Parent::Page(page), "Screen", rect);
    let node = document.add_node(screen).unwrap();
    let action = Action::Navigate {
        target: None,
        transition: Default::default(),
    };
    let prop = Prop::Interactions(vec![Interaction {
        trigger: Trigger::Click,
        actions: vec![action],
    }]);
    document.apply(Op::Set { node, prop }).unwrap();
    with_server(Editor::new(document), |client| {
        let layers = client.call("get_layers", json!({})).unwrap();
        let screen = &layers["children"][0];
        let shown = screen.to_string();
        assert!(shown.contains("an action without a target"), "{shown}");
        let back = json!([{ "trigger": "click", "actions": [{ "action": "back" }] }]);
        let error = set(client, &screen["id"], back.clone()).unwrap_err();
        assert!(error.contains("empty list first"), "{error}");
        set(client, &screen["id"], json!([])).unwrap();
        set(client, &screen["id"], back).unwrap();
    });
}

#[test]
fn a_button_switches_to_dark_and_counts() {
    let editor = with_server(Editor::new(Document::new()), |client| {
        let [first, ..] = screens(client);
        let colors = json!({ "collection": "Colors", "modes": ["Light", "Dark"], "variables": [
            { "name": "page", "kind": "color", "values": { "Light": "#FFFFFF", "Dark": "#000000" } },
        ] });
        let color = client.call("set_variables", colors).unwrap()[0]["id"].clone();
        let numbers = json!({ "collection": "Numbers", "variables": [
            { "name": "width", "kind": "number", "values": { "Mode 1": 30 } },
        ] });
        let width = client.call("set_variables", numbers).unwrap()[0]["id"].clone();
        let updates = json!([{ "id": first[0], "props": { "fill": color } }]);
        client
            .call("update_layers", json!({ "updates": updates }))
            .unwrap();
        let bind = json!({ "id": first[1], "property": "width", "variable": width });
        client.call("bind_variable", bind).unwrap();

        let act = |action: Value| json!([{ "trigger": "click", "actions": [action] }]);
        let both = json!([{ "trigger": "click", "actions": [
            { "action": "set_mode", "collection": "Colors", "mode": "Dark" },
            { "action": "set_variable", "variable": width, "to": "width + 5" },
        ] }]);
        let shown = set(client, &first[1], both.clone()).unwrap();
        assert_eq!(shown["interactions"], both);
        for (wrong, reason) in [
            (
                json!({ "action": "set_mode", "collection": "Colors", "mode": "Blue" }),
                "Light",
            ),
            (
                json!({ "action": "set_mode", "collection": "Sizes", "mode": "Dark" }),
                "Colors",
            ),
            (
                json!({ "action": "set_variable", "variable": "v999", "to": "1" }),
                "not exist",
            ),
            (
                json!({ "action": "set_variable", "variable": width, "to": "1 +" }),
                "to: ",
            ),
            (
                json!({ "action": "set_variable", "variable": width, "to": "true" }),
                "a number",
            ),
        ] {
            let error = set(client, &first[1], act(wrong)).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    });
    let document = editor.source().clone();
    let page = &document.pages()[0];
    let screen = page.children[0];
    let button = document.node(screen).unwrap().children[0];
    let mut player = Player::new(document.clone(), page.id, screen, Arc::default()).unwrap();
    // The colors and widths that somebody sees.
    let looks = |player: &Player| {
        let scene = player.view().remove(0).scene;
        let item = |id| scene.items.iter().find(|item| item.node == id).unwrap();
        let color = item(screen).fills[0].color().unwrap().to_string();
        (color, item(button).extent.width())
    };
    let before = looks(&player);
    player.handle(PlayerEvent::Press(Point::new(10.0, 10.0)));
    player.handle(PlayerEvent::Release(Point::new(10.0, 10.0)));
    let after = looks(&player);
    assert_ne!(before.0, after.0);
    assert!(after.0.starts_with("#000000"), "{after:?}");
    assert_eq!(after.1, before.1 + 5.0);
}
