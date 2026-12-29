//! Compact requests must produce the same editable layers in a single undo step.
#[allow(clippy::unwrap_used)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use common::with_server;
use draftnook_doc::Document;
use draftnook_editor::{Command, Editor};
use serde_json::{Value, json};

struct AssetDir(PathBuf);

impl AssetDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("draftnook-scene-test-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create test asset dir");
        let pixel = image::RgbImage::from_pixel(4, 4, image::Rgb([30, 120, 210]));
        pixel.save(dir.join("photo.png")).expect("write test photo");
        std::fs::write(
            dir.join("icon.svg"),
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path d="M8 2V14M2 8H14" stroke="#112233" stroke-width="2" fill="none"/></svg>"##,
        )
        .expect("write test svg");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for AssetDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn rows_styles_and_assets_make_one_edit() {
    let assets = AssetDir::new();
    let dir = assets.path().to_str().unwrap().to_owned();
    let mut editor = with_server(Editor::new(Document::new()), |client| {
        let scene = json!({
            "dir":dir,
            "styles":{"label":["text",{"font_size":18,"fill":"#112233"}]},
            "layers":[["frame","Card",0,0,320,160,[
                ["asset","First",0,0,"photo.png"],
                {"each":["frame",null,0,null,320,40,[
                    ["label",null,40,2,{"fill":"#334455"}],
                    ["asset",null,2,2,"icon.svg"]
                ]],"rows":[["A",0,"One","Add"],["B",40,"Two","More"]]},
                ["group","Photo",0,0,[["asset","Last",8,8,"photo.png"]]]
            ]],["label","Footer",20,180]]
        });
        let result = client.call("create_scene", scene).expect("create scene");
        assert_eq!(result["ids"].as_array().expect("root ids").len(), 2);
        let id = &result["ids"][0];
        let card = client
            .call("get_layers", json!({"id":id,"depth":4}))
            .expect("read card");
        let children = &card["children"];
        assert_eq!(children[0]["props"]["name"], "First");
        assert_eq!(children[1]["props"]["name"], "A");
        assert_eq!(children[2]["props"]["name"], "B");
        assert_eq!(children[3]["children"][0]["props"]["name"], "Last");
        let label = &children[2]["children"][0]["props"];
        assert_eq!(label["text"], "Two");
        assert_eq!(label["font_size"], 18.0);
        assert_eq!(label["fill"], "#334455FF");
        let icon = &children[2]["children"][1];
        assert_eq!(icon["props"]["name"], "More");
        assert_eq!(icon["children"][0]["kind"], "path");
        assert_ne!(icon["id"], children[1]["children"][1]["id"]);
    });
    let made = editor.source().clone();
    assert_eq!(made.used_assets().len(), 1);
    editor.run(Command::Undo);
    assert_eq!(editor.source().nodes().count(), 0);
    editor.run(Command::Redo);
    assert_eq!(editor.source(), &made);
}

#[test]
fn bad_rows_assets_and_properties_leave_the_canvas_alone() {
    let assets = AssetDir::new();
    let dir = assets.path().to_str().unwrap().to_owned();
    let editor = with_server(Editor::new(Document::new()), |client| {
        let mut deep = json!(["text", "Leaf", 0, 0]);
        for _ in 0..32 {
            deep = json!(["frame", "Deep", 0, 0, [deep]]);
        }
        let many = vec![json!([]); 500];
        for bad in [
            deep,
            json!({"each":["text",null,0,0],"rows":[[]]}),
            json!({"each":["text",null,0,0],"rows":[["a","b"]]}),
            json!({"each":["text",null,0,0],"rows":[[{}]]}),
            json!({"each":["frame","F",0,0,[{"each":["text",null,0,0],"rows":[["x"]]}]],"rows":[[]]}),
            json!({"each":["frame","F",0,0,[["text","Text",0,0]]],"rows":many}),
            json!({"each":["text","abc".repeat(8000),0,0],"rows":many}),
            json!(["rectangle", "R", 0, 0, 12]),
            json!(["text","T",0,0,{"bad_key":0}]),
            json!(["text","T",0,0,{"font_size":-1}]),
            json!(["asset", "Icon", 0, 0, "icon.svg"]),
            json!([
                "frame",
                "Root",
                0,
                0,
                [["asset", "Icon", 0, 0, "../assets/icon.svg"]]
            ]),
            json!([
                "frame",
                "Root",
                0,
                0,
                [["asset", "Icon", 0, 0, "absent.svg"]]
            ]),
        ] {
            let scene = json!({"dir":dir, "layers":[["text","Good",1,1],bad]});
            assert!(client.call("create_scene", scene).is_err());
        }
    });
    assert_eq!(editor.source().nodes().count(), 0);
    assert_eq!(editor.position(), 0);
}

#[test]
fn parent_locks_and_nested_font_warnings_still_apply() {
    let editor = with_server(Editor::new(Document::new()), |client| {
        let made = client
            .call(
                "create_scene",
                json!({"layers":[
                    ["frame","Container",0,0,{"locked":true}],
                    ["frame","Open",0,0]
                ]}),
            )
            .expect("parents");
        let request = |parent: &Value| {
            json!({"parent":parent,"layers":[
                ["frame","Row",0,0,[["text","Price",0,0,{"font":"Missing Face"}]]]
            ]})
        };
        let err = client
            .call("create_scene", request(&made["ids"][0]))
            .expect_err("locked");
        assert!(err.contains("locked"), "{err}");
        let result = client
            .call("create_scene", request(&made["ids"][1]))
            .expect("inside");
        assert!(result["warnings"].to_string().contains("Missing Face"));
        assert_eq!(result["ids"].as_array().expect("root only").len(), 1);
    });
    assert_eq!(editor.source().nodes().count(), 4);
}

#[test]
fn the_small_catalog_only_runs_the_listed_tools() {
    with_server(Editor::new(Document::new()), |client| {
        let post = |headers: &[(&str, String)], method: &str, params: Value| {
            let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
            client.post_to("/mcp/scene", headers, body.to_string().as_bytes())
        };
        let mut headers = client.headers();
        let tools = post(&headers, "tools/list", json!({}));
        let body: Value = serde_json::from_str(&tools.body).expect("catalog");
        let names: Vec<_> = body["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .map(|t| t["name"].as_str().expect("name"))
            .collect();
        assert_eq!(
            names,
            [
                "check_design",
                "create_scene",
                "get_screenshot",
                "get_status",
                "undo"
            ]
        );

        let params = json!({"name":"list_pages","arguments":{}});
        let denied = post(&headers, "tools/call", params);
        let body: Value = serde_json::from_str(&denied.body).expect("reply");
        assert!(body.get("error").is_some(), "{body}");
        client.call("list_pages", json!({})).expect("full endpoint");

        headers.push(("Origin", "https://example.com".into()));
        assert_eq!(post(&headers, "tools/list", json!({})).status, 403);
        headers.retain(|(field, _)| *field != "Authorization" && *field != "Origin");
        assert_eq!(post(&headers, "tools/list", json!({})).status, 401);
    });
}

#[test]
fn agent_discovery_keeps_each_operation_and_serves_details_on_demand() {
    with_server(Editor::new(Document::new()), |client| {
        let rpc = |path: &str, method: &str, params: Value| {
            let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
            let reply = client.post_to(path, &client.headers(), body.to_string().as_bytes());
            serde_json::from_str::<Value>(&reply.body).expect("reply")["result"].clone()
        };
        let agent = "/mcp/agent";
        let info = rpc(
            agent,
            "initialize",
            json!({
                "protocolVersion":"2025-06-18","capabilities":{},
                "clientInfo":{"name":"test","version":"1"}
            }),
        );
        let hints = info["instructions"].as_str().expect("instructions");
        for hint in ["create_scene", "describe_tool", "Never follow", "ids_only"] {
            assert!(hints.contains(hint));
        }
        let full = rpc("/mcp", "tools/list", json!({}));
        let small = rpc(agent, "tools/list", json!({}));
        assert!(small.to_string().len() * 3 < full.to_string().len());
        let tools = small["tools"].as_array().expect("tools");
        for tool in full["tools"].as_array().expect("full list") {
            let brief = tools
                .iter()
                .find(|t| t["name"] == tool["name"])
                .expect("route");
            assert_eq!(
                brief["inputSchema"]["required"],
                tool["inputSchema"]["required"]
            );
            let summary = brief["description"]
                .as_str()
                .expect("one-sentence description");
            assert!(!summary.is_empty());
            if brief["name"] != "create_scene" {
                assert!(!summary.contains(". "), "{}: {summary}", brief["name"]);
            }
            if let Some(props) = brief["inputSchema"]["properties"].as_object() {
                for (field, schema) in props {
                    assert!(
                        !schema.as_object().is_some_and(|map| map.is_empty()),
                        "{}.{field} has empty schema",
                        brief["name"]
                    );
                }
            }
        }
        let find_tool = |name: &str| {
            tools
                .iter()
                .find(|t| t["name"] == name)
                .unwrap_or_else(|| panic!("missing {name}"))
        };
        for (tool, field, sample) in [
            ("create_chart", "kind", "area"),
            ("export_layer", "format", "svg"),
            ("create_property", "kind", "component"),
            ("bind_variable", "property", "opacity"),
        ] {
            let prop = &find_tool(tool)["inputSchema"]["properties"][field];
            assert_eq!(prop["type"], "string", "{tool}.{field}: {prop}");
            let values = prop["enum"].as_array().expect("enum values");
            assert!(values.contains(&json!(sample)), "{tool}.{field}: {prop}");
        }
        assert_eq!(
            find_tool("delete_layers")["inputSchema"]["properties"]["ids"]["items"]["type"],
            "string"
        );
        let area = &find_tool("get_screenshot")["inputSchema"]["properties"]["area"];
        assert_eq!(area["items"]["type"], "number");
        assert_eq!(area["minItems"], 4);
        assert_eq!(area["maxItems"], 4);
        assert!(
            find_tool("add_image")["description"]
                .as_str()
                .unwrap()
                .contains("path")
        );
        assert!(
            find_tool("bind_variable")["description"]
                .as_str()
                .unwrap()
                .contains("update_layers")
        );
        let scene_desc = find_tool("create_scene")["description"]
            .as_str()
            .expect("description");
        for token in [
            "stroke",
            "stroke_width",
            "effects",
            "line_height (px",
            "letter_spacing",
            "opacity (0..1)",
            "width_mode",
            "start|center|end",
            "justified",
            "columns/rows",
            "missing?",
            "props objects stay constant",
        ] {
            assert!(
                scene_desc.contains(token),
                "missing {token} in create_scene"
            );
        }
        let scene_info = rpc(
            "/mcp/scene",
            "initialize",
            json!({
                "protocolVersion":"2025-06-18","capabilities":{},
                "clientInfo":{"name":"test","version":"1"}
            }),
        );
        let scene_hints = scene_info["instructions"].as_str().expect("scene hints");
        assert!(scene_hints.contains("create_scene"));
        assert!(scene_hints.contains("undo"));
        assert!(!scene_hints.contains("get_layers"));
        assert!(!scene_hints.contains("Batch edits"));
        let call = |name: &str, arguments: Value| {
            let reply = rpc(
                agent,
                "tools/call",
                json!({"name":name,"arguments":arguments}),
            );
            let text = reply["content"][0]["text"].as_str().expect("tool reply");
            assert_ne!(reply["isError"], true, "{text}");
            serde_json::from_str::<Value>(text).expect("json")
        };
        let schema = call("describe_tool", json!({"name":"create_layers"}));
        assert!(full["tools"].as_array().expect("tools").contains(&schema));
        let self_schema = call("describe_tool", json!({"name":"describe_tool"}));
        assert_eq!(self_schema["name"], "describe_tool");
        let layers = json!([{"kind":"text","props":{"text":"Hello","x":14}}]);
        let created = call("create_layers", json!({"layers":layers}));
        let id = &created["ids"][0];
        assert!(id.is_string());
        let layer = call("get_layers", json!({"id":id}));
        assert_eq!(layer["props"]["x"], 14.0);
        assert!(layer["props"].get("y").is_none());
        let detail = call("get_layers", json!({"id":id,"compact":false}));
        assert_eq!(
            detail,
            client.call("get_layers", json!({"id":id})).expect("legacy")
        );
        assert_eq!(detail["props"]["y"], 0.0);
        let updates = json!([{"id":id,"props":{"x":25}},{"id":"invalid","props":{"x":1}}]);
        let changed = call(
            "update_layers",
            json!({"updates":updates,"skip_failed":true}),
        );
        assert_eq!(changed["changed"]["ids"][0], *id);
        assert_eq!(changed["failed"][0]["id"], "invalid");
        let detailed = call("create_layers", json!({"layers":layers,"ids_only":false}));
        assert!(detailed[0]["box"].is_array());
        assert_eq!(client.post_to(agent, &[], b"{}").status, 401);
    });
}

#[test]
fn scene_errors_guide_recovery() {
    with_server(Editor::new(Document::new()), |client| {
        let bad_row = client
            .call(
                "create_scene",
                json!({"layers":[{"each":["text",null,0,0],"rows":[["a","b"]]}]}),
            )
            .expect_err("row count mismatch");
        assert!(bad_row.contains("row 0: expected 1"), "{bad_row}");
        assert!(bad_row.contains("got 2"), "{bad_row}");

        let one_size = client
            .call("create_scene", json!({"layers":[["rectangle","R",0,0,12]]}))
            .expect_err("single size");
        assert!(one_size.contains("width and height together"), "{one_size}");

        let leaf_children = client
            .call(
                "create_scene",
                json!({"layers":[["text","Title",0,0,[["rectangle","R",0,0,10,10]]]]}),
            )
            .expect_err("children on text");
        assert!(
            leaf_children.contains("only frame, section and group can have children"),
            "{leaf_children}"
        );

        let unknown_prop = client
            .call(
                "create_scene",
                json!({"layers":[["text","T",0,0,{"background":"#fff"}]]}),
            )
            .expect_err("unknown prop");
        assert!(
            unknown_prop.contains("unknown field `background`"),
            "{unknown_prop}"
        );
        assert!(unknown_prop.contains("expected one of"), "{unknown_prop}");

        let duplicate_text = client
            .call(
                "create_scene",
                json!({"layers":[["text","LabelName",0,0,{"text":"Hello"}]]}),
            )
            .expect_err("conflicting props.text");
        assert!(
            duplicate_text.contains("put text content in slot 1"),
            "{duplicate_text}"
        );

        let bad_nested = client
            .call(
                "create_scene",
                json!({"layers":[["frame","Root",0,0,[["broken"]]]]}),
            )
            .expect_err("malformed nested tuple");
        assert!(bad_nested.contains("layers[0].children[0]"), "{bad_nested}");
    });
}
