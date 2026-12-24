//! Other documents than a small design: large ones, decks, boards and libraries.
#![allow(clippy::unwrap_used)]

mod common;

use std::io::Cursor;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use common::{Client, with_server};
use draftnook_doc::kurbo::{Rect, Size};
use draftnook_doc::{
    BoardLayer, BoardShape, Color, Component, Document, DocumentKind, Fill, Item, Library, Node,
    NodeKind, Parent, TextContent, VariableKind, home_screens, sample,
};
use draftnook_editor::Editor;
use serde_json::{Value, json};

fn page(client: &Client) -> Value {
    client.call("get_layers", json!({})).unwrap()
}

#[test]
fn an_agent_works_on_what_the_user_has_selected() {
    let mut editor = Editor::new(sample::cards(200));
    let first = editor.document().pages()[0].children[0];
    editor.select(first);
    let editor = with_server(editor, |client| {
        let find = |skip: usize| {
            let found = client.call("find_layers", json!({ "name": "", "skip": skip }));
            found.unwrap()
        };
        assert!(find(0)["next"].as_str().unwrap().contains("150 of 200"));
        assert_eq!(find(150)["items"].as_array().unwrap().len(), 50);
        let selected = client.call("get_selection", json!({})).unwrap();
        let id = selected["items"][0]["id"].clone();
        client
            .call("delete_layers", json!({ "ids": [id] }))
            .unwrap();
        let selected = client.call("get_selection", json!({})).unwrap();
        assert_eq!(selected["items"], json!([]));
        client.call("undo", json!({})).unwrap();
    });
    assert_eq!(editor.document().nodes().count(), 200);
}

#[test]
fn photos_can_be_jpg_or_webp() {
    with_server(Editor::new(Document::new()), |client| {
        for format in [image::ImageFormat::Jpeg, image::ImageFormat::WebP] {
            let mut file = Cursor::new(vec![]);
            let picture = image::RgbImage::from_pixel(80, 40, image::Rgb([200, 30, 30]));
            picture.write_to(&mut file, format).unwrap();
            let data = STANDARD.encode(file.into_inner());
            let made = client.call("add_image", json!({ "name": "Photo", "data": data }));
            assert_eq!(made.unwrap()[0]["box"], json!([0.0, 0.0, 80.0, 40.0]));
        }
        let picture = client.call("get_screenshot", json!({})).unwrap();
        assert_eq!(picture["mimeType"], "image/png");
    });
}

#[test]
fn a_very_large_design_answers_in_time() {
    let measure = |text: &TextContent| Size::new(text.size * text.text.len() as f64, text.size);
    let document = home_screens(300, measure);
    with_server(Editor::new(document), |client| {
        let screen = page(client)["children"][0]["id"].clone();
        for (tool, arguments) in [
            ("get_layers", json!({})),
            ("find_layers", json!({ "name": "a" })),
            ("find_layers", json!({ "text": "e" })),
            ("check_design", json!({ "id": screen })),
            ("get_screenshot", json!({ "id": screen })),
        ] {
            client.call(tool, arguments).unwrap();
        }
        let error = client.call("check_design", json!({})).unwrap_err();
        assert!(error.contains("one screen after"), "{error}");
    });
}

#[test]
fn a_deck_gets_a_slide() {
    let mut deck = Document::of_kind(DocumentKind::Deck);
    if deck.pages().is_empty() {
        deck.add_page("Slides");
    }
    with_server(Editor::new(deck), |client| {
        let before = page(client)["children"].as_array().map_or(0, Vec::len);
        let title = json!({ "kind": "text", "props": { "text": "Results" } });
        let slide = json!({ "kind": "frame", "props": { "name": "Results", "width": 1920,
            "height": 1080, "fill": "#FFFFFF" }, "children": [title] });
        client
            .call("create_layers", json!({ "layers": [slide] }))
            .unwrap();
        let children = page(client)["children"].clone();
        assert_eq!(children.as_array().unwrap().len(), before + 1);
        let id = &children[before]["id"];
        client.call("check_design", json!({ "id": id })).unwrap();
        client
            .call("duplicate_layers", json!({ "ids": [id] }))
            .unwrap();
        client
            .call("delete_layers", json!({ "ids": [id] }))
            .unwrap();
        let first = client.call("list_pages", json!({})).unwrap()[0]["id"].clone();
        assert!(client.call("delete_page", json!({ "id": first })).is_err());
    });
}

#[test]
fn a_board_is_read_and_its_notes_are_moved() {
    let mut board = Document::of_kind(DocumentKind::Board);
    let first = board.pages().first().map(|page| page.id);
    let parent = Parent::Page(first.unwrap_or_else(|| board.add_page("Board")));
    let text = |text: &str| TextContent::new(text);
    for (name, layer) in [
        (
            "Idea",
            BoardLayer::Sticky {
                wide: false,
                text: text("Buy milk"),
            },
        ),
        (
            "Step",
            BoardLayer::Shape {
                shape: BoardShape::Diamond,
                text: text("Ready?"),
            },
        ),
    ] {
        let rect = Rect::new(0.0, 0.0, 200.0, 200.0);
        let node = Node::shape(
            parent,
            name,
            rect,
            Color::hex(0xFFE08A),
            NodeKind::Board(layer),
        );
        board.add_node(node).unwrap();
    }
    with_server(Editor::new(board), |client| {
        let layers = page(client)["children"].clone();
        assert_eq!(
            [&layers[0]["kind"], &layers[1]["kind"]],
            ["sticky", "diagram_shape"]
        );
        let updates = json!([{ "id": layers[0]["id"], "props": { "x": 300 } }]);
        client
            .call("update_layers", json!({ "updates": updates }))
            .unwrap();
        assert_eq!(page(client)["children"][0]["props"]["x"], 300.0);
        let found = client
            .call("find_layers", json!({ "text": "milk" }))
            .unwrap();
        assert_eq!(found["items"][0]["id"], layers[0]["id"]);
        assert_eq!(found["items"][0]["text"], "Buy milk");
        client.call("check_design", json!({})).unwrap();
        client.call("get_screenshot", json!({})).unwrap();
    });
}

/// A library with a component and a color.
fn library() -> Library {
    let mut document = Document::new();
    let parent = Parent::Page(document.add_page("Page 1"));
    let mut node = Node::frame(parent, "Badge", Rect::new(0.0, 0.0, 60.0, 30.0));
    node.component = Some(Component::default());
    document.add_node(node).unwrap();
    let mut editor = Editor::new(document);
    let colors = editor.add_collection();
    editor.add_variable(colors, VariableKind::Color);
    let variable = editor.document().collections()[0].variables[0].id;
    let color = editor.variable_color(variable).unwrap();
    let badge = editor.source().components().next().unwrap().1;
    let fill = draftnook_doc::Prop::Fills(vec![Fill::solid(color)]);
    editor.commit(vec![draftnook_doc::Op::Set {
        node: badge,
        prop: fill,
    }]);
    let file = editor.file_id();
    let items = editor.source().own_items().into_iter();
    let items = items.map(|(id, kind, name)| Item {
        id: file.item(id),
        kind,
        name: name.to_owned(),
        hash: "1".to_owned(),
    });
    Library {
        id: file,
        name: "Shared".to_owned(),
        version: 1,
        items: items.collect(),
        document: editor.source().with_shared_ids(file),
    }
}

#[test]
fn what_comes_from_a_library_stays_as_it_is() {
    let library = library();
    let mut editor = Editor::new(Document::new());
    let badge = library.document.components().next().unwrap().1;
    editor.set_libraries(vec![library]);
    editor.place_component(badge, None);
    with_server(editor, |client| {
        let instance = page(client)["children"][0].clone();
        assert_eq!(instance["kind"], "instance");
        let component = &instance["component"];
        let new = json!({ "component": component, "x": 100 });
        client.call("create_instance", new).unwrap();
        let variables = client.call("list_variables", json!({})).unwrap();
        let color = &variables["items"][0]["id"];
        for (tool, arguments) in [
            ("delete_tokens", json!({ "ids": [color] })),
            ("rename_token", json!({ "id": color, "name": "Other" })),
            ("delete_layers", json!({ "ids": [component] })),
            (
                "update_layers",
                json!({ "updates": [{ "id": component, "props": { "width": 5 } }] }),
            ),
        ] {
            let error = client.call(tool, arguments);
            assert!(error.unwrap_err().contains("library"), "{tool}");
        }
    });
}

#[test]
fn stars_have_points() {
    with_server(Editor::new(Document::new()), |client| {
        let layers = json!([{ "kind": "star" }, { "kind": "star", "props": { "name": "Sun", "points": 12 } }]);
        let made = client.call("create_layers", json!({ "layers": layers }));
        let made = made.unwrap();
        for (star, name, points) in [(0, "Star", 5), (1, "Sun", 12)] {
            let read = client.call("get_layers", json!({ "id": made[star]["id"] }));
            let read = read.unwrap();
            assert_eq!(read["kind"], "star");
            assert_eq!(read["props"]["name"], name);
            assert_eq!(read["props"]["points"], points);
        }
    });
}
