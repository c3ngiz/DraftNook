//! SVG files and pictures from agents, and the way back.
#![allow(clippy::unwrap_used)]

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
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

/// 30 x 20 pixels.
fn picture() -> Vec<u8> {
    let page =
        json!({ "layers": [{ "kind": "rectangle", "props": { "width": 30, "height": 20 } }] });
    let mut png = String::new();
    with_server(Editor::new(Document::new()), |client| {
        let made = client.call("create_layers", page).unwrap();
        let shot = client
            .call("get_screenshot", json!({ "id": made[0]["id"] }))
            .unwrap();
        png = shot["data"].as_str().unwrap().to_owned();
    });
    STANDARD.decode(png).unwrap()
}

#[test]
fn a_picture_keeps_its_proportions() {
    let file = picture();
    let data = STANDARD.encode(&file);
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let add = |more: Value| {
            let mut new = json!({ "name": "Photo", "data": data, "x": 5, "y": 6 });
            new.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            client.call("add_image", new)
        };
        for (more, size) in [
            (json!({}), [30.0, 20.0]),
            (json!({ "width": 300 }), [300.0, 200.0]),
            (json!({ "height": 10 }), [15.0, 10.0]),
            (json!({ "width": 50, "height": 50 }), [50.0, 50.0]),
            (
                json!({ "data": format!("data:image/png;base64,{data}") }),
                [30.0, 20.0],
            ),
        ] {
            let made = add(more).unwrap();
            assert_eq!(made[0]["box"], json!([5.0, 6.0, size[0], size[1]]));
        }
        let half = STANDARD.encode(&file[..file.len() / 2]);
        for (more, reason) in [
            (json!({ "data": "C:/Users/photo.png" }), "no Base64"),
            (json!({ "data": "https://example.com/a.png" }), "no Base64"),
            (json!({ "data": "" }), "data"),
            (json!({ "data": half }), "damaged"),
            (json!({ "data": STANDARD.encode("text") }), "JPG or WebP"),
            (json!({ "data": STANDARD.encode(CHART) }), "import_svg"),
            (json!({ "width": 0 }), "larger than 0"),
            (json!({ "width": -5, "height": 5 }), "larger than 0"),
            (json!({ "parent": "99" }), "99"),
        ] {
            let error = add(more).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
    });
    let document = editor.source();
    assert_eq!(document.nodes().count(), 5);
    let assets = document.used_assets();
    assert_eq!(assets.len(), 1);
    let asset = document.asset(*assets.first().unwrap()).unwrap();
    assert_eq!(*asset.bytes, file);
    editor.run(Command::Undo);
    assert_eq!(editor.source().nodes().count(), 4);
}

#[test]
fn a_picture_can_be_loaded_from_a_local_path() {
    let file = picture();
    let dir = std::env::temp_dir().join(format!("draftnook-mcp-img-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png_path = dir.join("photo.png");
    let svg_path = dir.join("chart.svg");
    let txt_path = dir.join("notes.txt");
    std::fs::write(&png_path, &file).unwrap();
    std::fs::write(&svg_path, CHART).unwrap();
    std::fs::write(&txt_path, "not an image").unwrap();

    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let made = client
            .call(
                "add_image",
                json!({
                    "name": "Local photo",
                    "path": png_path.to_str().unwrap(),
                    "x": 10,
                    "y": 20,
                    "width": 60
                }),
            )
            .unwrap();
        assert_eq!(made[0]["box"], json!([10.0, 20.0, 60.0, 40.0]));

        for (request, reason) in [
            (json!({ "name": "Missing" }), "data or path"),
            (
                json!({ "name": "Both", "data": STANDARD.encode(&file), "path": png_path.to_str().unwrap() }),
                "not both",
            ),
            (
                json!({ "name": "Relative", "path": "photo.png" }),
                "absolute path",
            ),
            (
                json!({ "name": "Dir", "path": dir.to_str().unwrap() }),
                "point to a file",
            ),
            (
                json!({ "name": "Svg", "path": svg_path.to_str().unwrap() }),
                "import_svg",
            ),
            (
                json!({ "name": "Text", "path": txt_path.to_str().unwrap() }),
                "JPG or WebP",
            ),
            (
                json!({ "name": "Gone", "path": dir.join("missing.png").to_str().unwrap() }),
                "path:",
            ),
        ] {
            let error = client.call("add_image", request).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(editor.source().nodes().count(), 1);
    editor.run(Command::Undo);
    assert_eq!(editor.source().nodes().count(), 0);
}

fn export(client: &Client, id: &Value, format: &str) -> Result<Value, String> {
    client.call("export_layer", json!({ "id": id, "format": format }))
}

#[test]
fn a_layer_becomes_svg_and_css() {
    with_server(Editor::new(Document::new()), |client| {
        let made = svg(client, CHART).unwrap();
        let chart = &made["layers"][0]["id"];
        let first = export(client, chart, "svg").unwrap();
        let content = first["content"].as_str().unwrap();
        assert!(
            content.starts_with("<svg") && content.contains("#7C3AED"),
            "{content}"
        );
        // The same shapes after another round, with one more frame around them.
        let again = svg(client, content).unwrap();
        let again = export(client, &again["layers"][0]["id"], "svg").unwrap();
        let paths = |svg: &Value| {
            let lines = svg["content"].as_str().unwrap().lines().map(str::trim);
            let paths = lines.filter(|line| line.starts_with("<path"));
            paths.map(str::to_owned).collect::<Vec<_>>()
        };
        assert_eq!(paths(&first).len(), 2);
        assert_eq!(paths(&again), paths(&first));

        let css = export(client, chart, "css").unwrap();
        assert!(
            css["content"].as_str().unwrap().contains("width: 200px"),
            "{css}"
        );
        for picture in css["pictures"].as_array().unwrap() {
            export(client, &picture["id"], "svg").unwrap();
        }
        let theme = json!({ "collection": "Theme", "variables": [
            { "name": "accent", "kind": "color", "values": { "Mode 1": "#4F46E5" } },
        ] });
        let color = client.call("set_variables", theme).unwrap()[0]["id"].clone();
        let card = json!([{ "kind": "frame", "props": { "fill": color } }]);
        let card = client
            .call("create_layers", json!({ "layers": card }))
            .unwrap();
        let css = export(client, &card[0]["id"], "css").unwrap();
        assert!(css["content"].as_str().unwrap().contains("var(--"), "{css}");
        assert!(
            export(client, &json!("99"), "svg")
                .unwrap_err()
                .contains("99")
        );
        let error = export(client, chart, "exe").unwrap_err();
        assert!(error.contains("svg") && error.contains("css"), "{error}");
    });
}

#[test]
fn a_photo_does_not_flood_the_answer() {
    // Noise cannot be compressed.
    let mut value = 1_u32;
    let noise = image::RgbImage::from_fn(300, 300, |_, _| {
        image::Rgb([0; 3].map(|_: u8| {
            value = value.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (value >> 24) as u8
        }))
    });
    let mut file = std::io::Cursor::new(vec![]);
    noise.write_to(&mut file, image::ImageFormat::Png).unwrap();
    let data = STANDARD.encode(file.into_inner());
    with_server(Editor::new(Document::new()), |client| {
        let photo = client.call("add_image", json!({ "name": "Noise", "data": data }));
        let photo = photo.unwrap()[0]["id"].clone();
        let error = export(client, &photo, "svg").unwrap_err();
        assert!(error.contains("200 KB is the limit"), "{error}");
        let short = json!({ "id": photo, "format": "svg", "pictures": false });
        let short = client.call("export_layer", short).unwrap();
        assert_eq!(short["left_out"], 1);
        let content = short["content"].as_str().unwrap();
        assert!(
            content.contains("<image ") && content.ends_with("</svg>\n"),
            "{content}"
        );
    });
}
