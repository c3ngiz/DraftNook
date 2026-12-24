//! SVG files and pictures from agents.
#![allow(clippy::unwrap_used)]

mod common;

use common::{Client, with_server};
use draftnook_doc::{Document, NodeKind};
use draftnook_editor::{Command, Editor};
use serde_json::{Value, json};

const CHART: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">
    <path id="area" d="M0 100 L50 40 L100 60 L200 10 L200 100 Z" fill="#7C3AED"/>
    <circle cx="50" cy="40" r="4" fill="none" stroke="#000" stroke-width="2"/>
</svg>"##;

fn svg(client: &Client, text: &str) -> Result<Value, String> {
    client.call(
        "import_svg",
        json!({ "name": "Chart", "svg": text, "x": 30, "y": 40 }),
    )
}

#[test]
fn a_chart_from_svg_follows_a_variable() {
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let theme = json!({ "collection": "Theme", "variables": [
            { "name": "accent", "kind": "color", "values": { "Mode 1": "#4F46E5" } },
        ] });
        let color = client.call("set_variables", theme).unwrap()[0]["id"].clone();
        let made = svg(client, CHART).unwrap();
        let chart = &made["layers"][0];
        assert_eq!(chart["box"], json!([30.0, 40.0, 200.0, 100.0]));
        assert!(made.get("missing").is_none(), "{made}");
        let area = &chart["children"][0];
        assert_eq!(area["name"], "area");
        let update = json!([{ "id": area["id"], "props": { "fill": color } }]);
        client
            .call("update_layers", json!({ "updates": update }))
            .unwrap();
        let read = client
            .call("get_layers", json!({ "id": area["id"] }))
            .unwrap();
        assert_eq!(
            [&read["kind"], &read["props"]["fill"]],
            [&json!("path"), &color]
        );
    });
    editor.run(Command::Undo);
    editor.run(Command::Undo);
    assert_eq!(editor.source().nodes().count(), 0);
}

#[test]
fn a_broken_or_strange_svg_does_no_harm() {
    let picture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/draftnook-app/assets/icon.png"
    );
    assert!(std::path::Path::new(picture).exists());
    let editor = with_server(Editor::new(Document::new()), |client| {
        let many = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>{}</svg>",
            "<rect width='1' height='1'/>".repeat(1001)
        );
        let deep = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>{}</svg>",
            "<g>".repeat(100_000)
        );
        let laughs = "<!DOCTYPE svg [<!ENTITY a 'aaaaaaaaaa'><!ENTITY b '&a;&a;&a;&a;&a;&a;&a;&a;'>\
            <!ENTITY c '&b;&b;&b;&b;&b;&b;&b;&b;'><!ENTITY d '&c;&c;&c;&c;&c;&c;&c;&c;'>\
            <!ENTITY e '&d;&d;&d;&d;&d;&d;&d;&d;'><!ENTITY f '&e;&e;&e;&e;&e;&e;&e;&e;'>]>\
            <svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'><text>&f;&f;&f;</text>";
        for (text, reason) in [
            ("", "no SVG"),
            ("C:/icons/star.svg", "no SVG"),
            ("https://example.com/star.svg", "no SVG"),
            ("<svg", "svg"),
            ("<html></html>", "svg"),
            (&many, "too many"),
            (&deep, "svg"),
            (laughs, "svg"),
        ] {
            let error = svg(client, text).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
            assert!(error.len() < 500, "{error}");
        }
        // Many levels, but correct. Whatever happens, the server goes on.
        for levels in [1000, 5000] {
            let (open, close) = ("<g opacity='0.5'>".repeat(levels), "</g>".repeat(levels));
            let _ = svg(
                client,
                &format!(
                    "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>{open}{close}</svg>"
                ),
            );
        }
        // A link to a file is ignored, even if the file exists.
        let link = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>\
             <image href='{picture}' width='9' height='9'/></svg>"
        );
        let made = svg(client, &link).unwrap();
        assert!(made["layers"][0].get("children").is_none(), "{made}");
    });
    assert!(
        editor
            .source()
            .nodes()
            .all(|(_, node)| node.kind != NodeKind::Rectangle)
    );
    assert_eq!(editor.source().used_assets().len(), 0);
}
