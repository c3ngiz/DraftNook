//! What agents learn about a design.
#![allow(clippy::unwrap_used)]

mod common;

use common::with_server;
use draftnook_doc::sample;
use draftnook_editor::Editor;
use serde_json::json;

fn example() -> Editor {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/marlow.dnk");
    Editor::new(draftnook_file::open(path.as_ref()).unwrap())
}

#[test]
fn a_large_page_comes_in_parts() {
    with_server(Editor::new(sample::cards(1000)), |client| {
        let mut skip = 0;
        loop {
            let page = client.call("get_layers", json!({ "skip": skip })).unwrap();
            assert!(page.to_string().len() < 60_000);
            skip += page["children"].as_array().unwrap().len();
            if page.get("next").is_none() {
                break;
            }
        }
        assert_eq!(skip, 1000);
        let pages = client.call("list_pages", json!({})).unwrap();
        assert_eq!(pages[0]["layers"], 1000);
    });
}

#[test]
fn layers_components_and_variables_are_found() {
    with_server(example(), |client| {
        let page = client.call("get_layers", json!({ "depth": 1 })).unwrap();
        let first = &page["children"][0];
        assert_eq!(first["kind"], "frame", "{first}");
        assert!(first["child_count"].as_u64().unwrap() > 0);
        let inside = client.call("get_layers", json!({ "id": first["id"] }));
        assert_eq!(inside.unwrap()["props"]["name"], first["props"]["name"]);

        let components = client.call("list_components", json!({})).unwrap();
        let components = components["items"].as_array().unwrap();
        assert!(components.iter().any(|all| all.get("variant_of").is_some()));
        let variables = client.call("list_variables", json!({})).unwrap();
        let color = &variables["items"][0];
        assert_eq!(color["kind"], "color", "{color}");
        assert!(color["values"].as_object().unwrap().len() > 1);

        let error = client.call("get_layers", json!({ "id": "4711" }));
        assert!(error.unwrap_err().contains("no layer \"4711\""));
        let error = client.call("get_layers", json!({ "ID": "1" })).unwrap_err();
        assert!(error.contains("ID"), "{error}");
        assert_eq!(
            client.call("get_selection", json!({})).unwrap()["items"],
            json!([])
        );
    });
}
