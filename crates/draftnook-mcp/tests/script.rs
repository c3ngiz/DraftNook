//! `/mcp/script`: what the lines of a script do, and what agents read about it.
#![allow(clippy::unwrap_used)]

mod common;

use common::{Client, with_server};
use draftnook_doc::Document;
use draftnook_editor::Editor;
use serde_json::{Value, json};

const ICON: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\">\
    <path d=\"M2 2h20v20z\" fill=\"red\"/></svg>";
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAA\
    AABJRU5ErkJggg==";

fn blank(test: impl FnOnce(&Client) + Send) -> Editor {
    with_server(Editor::new(Document::new()), test)
}

fn call(client: &Client, tool: &str, arguments: Value) -> Value {
    let answer = client.call(tool, arguments);
    answer.unwrap_or_else(|error| panic!("{tool}: {error}"))
}

fn items(client: &Client, tool: &str) -> Vec<Value> {
    let answer = call(client, tool, json!({}));
    answer
        .get("items")
        .unwrap_or(&answer)
        .as_array()
        .unwrap()
        .clone()
}

/// What two layers have in common, although they are not the same one.
fn without_ids(mut layer: Value) -> Value {
    layer.as_object_mut().unwrap().remove("id");
    if let Some(children) = layer.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            *child = without_ids(child.take());
        }
    }
    layer
}

/// One field of each child.
fn children(layer: &Value, field: &str) -> Vec<Value> {
    let children = layer["children"].as_array().into_iter().flatten();
    children
        .map(|child| child.pointer(field).cloned().unwrap_or_default())
        .collect()
}

fn contains(text: &str, part: &str) {
    assert!(text.contains(part), "\"{part}\" is missing:\n{text}");
}

#[test]
fn pages_are_created_changed_and_filled() {
    blank(|client| {
        client.edit("page : Two");
        let page = items(client, "list_pages").pop().unwrap();
        assert_eq!(page["name"], "Two");
        let id = page["id"].as_str().unwrap();
        client.edit(&format!("page {id} index=0 #112233 : Second"));
        let page = &items(client, "list_pages")[0];
        assert_eq!(page["name"], "Second");
        assert_eq!(page["background"], "#112233FF");
        client.edit(&format!("in {id}\n rect 1,2,30,40 : there\n{id} : Third"));
        assert_eq!(children(&client.layer(id), "/props/name"), ["there"]);
        contains(
            &client.look("pages"),
            &format!("{id} 1 layers #123 : Third"),
        );

        // A copy of a page is a page.
        let copy = client.edit(&format!("dup {id} @copy : Copy")).key("copy");
        assert_eq!(children(&client.layer(&copy), "/props/name"), ["there"]);
        client.edit(&format!("delete {id} {copy}"));
        assert_eq!(items(client, "list_pages").len(), 1);
    });
}

const COMPONENTS: &str = "frame layout=row padding=8 @a : A
 text @at : One
frame layout=row padding=8 @b : B
 text @bt : Two
frame layout=row gap=4 @row : Row
component @a : First
component @b
variants : Toggle
 @a State=On
 @b State=Off
prop @at text Label
prop @bt text Label
in @row
 instance @a Label=Save
 instance @a State=Off Label=\"Not now\" opacity=0.5
 instance @b
  @bt 20/700 #F00 : Inner";

#[test]
fn components_have_variants_properties_and_instances() {
    blank(|client| {
        let made = client.edit(COMPONENTS);
        let [a, b, row] = ["a", "b", "row"].map(|name| made.key(name));
        let components = items(client, "list_components");
        let sets: Vec<_> = components
            .iter()
            .map(|component| &component["variant_of"])
            .collect();
        assert_eq!(sets, ["Toggle", "Toggle"]);
        let shown = client.layer(&row);
        assert_eq!(children(&shown, "/component"), [&*a, &b, &b]);
        assert_eq!(
            children(&shown, "/values/Label"),
            ["Save", "Not now", "Inner"]
        );
        let inner = &shown["children"][2]["children"][0]["props"];
        assert_eq!(
            (&inner["font_size"], &inner["fill"]),
            (&json!(20.0), &json!("#FF0000FF"))
        );

        // The same as with the single tool.
        let native = call(
            client,
            "create_instance",
            json!({
                "component": a, "parent": row, "values": { "State": "Off", "Label": "Not now" },
                "props": { "opacity": 0.5 },
            }),
        );
        assert!(native.is_array());
        let shown = client.layer(&row);
        assert_eq!(
            shown["children"][1]["values"],
            shown["children"][3]["values"]
        );

        let first = shown["children"][0]["id"].as_str().unwrap();
        client.edit(&format!("{first} State=Off Label=Go"));
        let changed = client.layer(first);
        assert_eq!(
            (&changed["component"], &changed["values"]["Label"]),
            (&json!(b), &json!("Go"))
        );
        client.edit(&format!("on {first} click change_to {a} smart 200ms"));
        assert_eq!(
            client.layer(first)["interactions"][0]["actions"][0]["target"],
            *a
        );
        // Also the one from the single tool, and the one that has just become one.
        let found = client.look(&format!("find component={b}"));
        assert_eq!(found.matches(" instance ").count(), 4, "{found}");
        let lines = client.look("components");
        contains(&lines, "variant of Toggle : State=On - First");
        contains(&lines, "Label:text=One");
    });
}

#[test]
fn components_need_no_separate_steps() {
    blank(|client| {
        let made = client.edit(
            "frame @c : C\n text @t : x\ncomponent @c : d\n prop @t text Say\nframe @v : V1\n\
             frame @w : V2\nvariants : Set\n @v S=a\n @w S=b\non @v click change_to @w\ndelete @c",
        );
        assert_eq!(made.made(), [made.key("v"), made.key("w")]);
        let components = items(client, "list_components");
        assert_eq!(components.len(), 2);
        assert!(
            components
                .iter()
                .all(|component| component["variant_of"] == "Set")
        );
    });
}

#[test]
fn variables_modes_and_styles_are_set() {
    blank(|client| {
        client.edit(
            "vars Theme Light,Dark\n bg #FFF|#000\n ink #132E45|#FFF\n link $ink\n n 4\n \
             yes true|false\n \"my text\" Hello|Hallo",
        );
        let variables = items(client, "list_variables");
        let kinds: Vec<_> = variables.iter().map(|variable| &variable["kind"]).collect();
        assert_eq!(
            kinds,
            ["color", "color", "color", "number", "boolean", "text"]
        );
        let both = |variable: &Value| variable["values"].as_object().unwrap().len() == 2;
        assert!(variables.iter().all(both));
        assert_eq!(variables[2]["values"]["Light"]["alias"], variables[1]["id"]);

        client.edit("vars Theme\n n 5|6");
        let changed = &items(client, "list_variables")[3];
        assert_eq!(changed["values"], json!({ "Light": 5.0, "Dark": 6.0 }));
        // A number is a text where only texts fit.
        client.edit("vars Theme\n \"my text\" 5");
        assert_eq!(items(client, "list_variables")[5]["values"]["Light"], "5");
    });
}

#[test]
fn layers_follow_variables_and_styles() {
    blank(|client| {
        client.edit("vars Theme Light,Dark\n bg #FFF|#000\n \"big n\" 5|6\n link $bg");
        let frame = client
            .edit("frame $bg radius=$\"big n\" mode=Theme:Dark @f : F")
            .key("f");
        let shown = client.layer(&frame);
        assert_eq!(shown["modes"], json!({ "Theme": "Dark" }));
        assert!(shown["bindings"]["radius"].is_string());
        let line = client.look(&format!("tree {frame}"));
        contains(&line, "$bg");
        contains(&line, "radius=$\"big n\"");
        contains(&line, "mode=Theme:Dark");
        client.edit(&format!("{frame} mode=Theme:none\np0 mode=Theme:Dark"));
        assert!(client.layer(&frame)["modes"].is_null());
        assert_eq!(
            items(client, "list_pages")[0]["modes"],
            json!({ "Theme": "Dark" })
        );

        let made = client.edit(
            "textstyle 30/800 line_height=36 -2% @big : title/big\ntext text_style=@big : Big\n\
             text text_style=title/big : Also",
        );
        for id in made.made() {
            assert_eq!(client.layer(&id)["props"]["font_size"], 30.0);
        }
        client.edit(&format!(
            "rename $link : anchor\nrename {} : title/huge",
            made.key("big")
        ));
        contains(&client.look("vars"), "anchor $bg|$bg");
        contains(
            &client.look("styles"),
            "text title/huge font=Inter font_size=30",
        );
        assert_eq!(items(client, "list_styles").len(), 1);
    });
}

#[test]
fn drawings_charts_and_pictures_are_the_same_as_with_single_tools() {
    blank(|client| {
        let same = |script: &str, native: &Value| {
            let new = client.edit(script).made();
            let native = native["id"].as_str().unwrap();
            let [new, native] = [&new[0], native].map(|id| without_ids(client.layer(id)));
            assert_eq!(new, native, "{script}");
        };
        let svg = json!({ "svg": ICON, "name": "Icon", "x": 3, "y": 4 });
        let native = call(client, "import_svg", svg);
        same(&format!("svg 3,4 name=Icon {ICON}"), &native["layers"][0]);
        let chart = json!({
            "kind": "area", "values": [1, 5, 3], "min": 0, "max": 9, "smooth": true,
            "color": "#FF0000", "width": 200, "height": 80, "x": 5, "y": 6, "name": "C",
        });
        let native = call(client, "create_chart", chart);
        same(
            "chart area 5,6,200,80 #F00 values=1,5,3 min=0 max=9 smooth : C",
            &native[0],
        );
        let image =
            json!({ "data": PIXEL, "name": "Pic", "x": 1, "y": 2, "width": 30, "height": 40 });
        let native = call(client, "add_image", image);
        same(
            &format!("image \"data={PIXEL}\" 1,2,30,40 : Pic"),
            &native[0],
        );

        let made = client.edit(&format!(
            "frame 0,0,90,90 @f : F\n rect : r\nimage \"data={PIXEL}\" 1,2,30,40 in=@f index=0 : Pic"
        ));
        let frame = client.layer(&made.key("f"));
        assert_eq!(children(&frame, "/props/name"), ["Pic", "r"]);

        // Other properties work as well, and later lines can use the names.
        let made = client.edit(&format!(
            "svg 1,1 opacity=0.5 @icon {ICON}\nchart line 1,1,90,40 #F00 values=1,2 @chart : Cc\n\
             @icon : Renamed\n@chart rotation=5"
        ));
        let icon = client.layer(&made.key("icon"));
        assert_eq!(
            (&icon["props"]["opacity"], &icon["props"]["name"]),
            (&json!(0.5), &json!("Renamed"))
        );
        assert_eq!(client.layer(&made.key("chart"))["props"]["rotation"], 5.0);
    });
}

#[test]
fn drawings_and_charts_keep_their_place_between_layers() {
    blank(|client| {
        let made = client.edit(&format!(
            "frame 0,0 layout=column gap=5 @f : Mix\n text 14 #132E45 : a\n \
             chart line w=300 h=80 #F00 values=1,2,3 : Ch\n svg name=Ic {ICON}\n \
             file Mark.svg : Logo\n text 14 #132E45 : b\nvars Cx\n inkx #010203\n\
             replace font_size=14 => 15 in=@f\nreplace #132E45 => $inkx in=@f"
        ));
        let mixed = client.layer(&made.key("f"));
        assert_eq!(
            children(&mixed, "/props/name"),
            ["a", "Ch", "Ic", "Logo", "b"]
        );
        let variable = &items(client, "list_variables")[0]["id"];
        for text in [0, 4] {
            let props = &mixed["children"][text]["props"];
            assert_eq!(
                (&props["font_size"], &props["fill"]),
                (&json!(15.0), variable)
            );
        }
        let made = client.edit(
            "frame 0,0,400,300 layout=column @w : W\n \
             chart bars w=fill h=100 #F00 values=1,2,3 : Bars",
        );
        let chart = &client.layer(&made.key("w"))["children"][0]["props"];
        let size = [&chart["width"], &chart["height"], &chart["width_mode"]];
        assert_eq!(size, [&json!(400.0), &json!(100.0), &json!("fill")]);
    });
}

#[test]
fn files_go_anywhere_and_together_with_instances() {
    blank(|client| {
        let made = client.edit(
            "frame @c : C\ncomponent @c\nframe 0,0,300,300 @f : F\n rect : r\n \
             file Mark.svg 5,6 @m : M\n instance @c : I",
        );
        let shown = client.layer(&made.key("f"));
        assert_eq!(children(&shown, "/props/name"), ["r", "M", "I"]);
        assert_eq!(shown["children"][1]["props"]["x"], 5.0);
        assert_eq!(shown["children"][1]["id"], *made.key("m"));
        contains(&made.text, "; file contents ");
        // At a place, next to other new layers.
        client.edit(&format!(
            "in {} 1\n rect : s\n file Mark.svg : N",
            made.key("f")
        ));
        let shown = client.layer(&made.key("f"));
        assert_eq!(children(&shown, "/props/name"), ["r", "s", "N", "M", "I"]);
        // Directly on a page.
        let made = client.edit("file Mark.svg 7,8 @top");
        let top = client.layer(&made.key("top"));
        assert_eq!(
            (&top["props"]["name"], &top["props"]["x"]),
            (&json!("Mark"), &json!(7.0))
        );
        // A file that is not there only stops its own lines.
        let text = client.wrong("rect : fine\nframe : G\n file Nothing.svg");
        contains(&text, "line 3 failed: ");
        contains(&text, "send the block of lines 2-3 again");
        contains(&text, "ok ");
    });
}

#[test]
fn layers_are_moved_copied_and_found() {
    blank(|client| {
        let made = client.edit(
            "vars Theme Light,Dark\n bg #FFF|#000\nframe 0,0,300,300 $bg @f : F\n rect : r\n \
             text @t : Big day\nframe 0,400,300,300 @g : G",
        );
        let [f, g, t] = ["f", "g", "t"].map(|name| made.key(name));
        let first = client.edit(&format!("in {f} 0\n ellipse : first")).made();
        assert_eq!(children(&client.layer(&f), "/props/name")[0], "first");
        client.edit(&format!("move {} {g} 0", first[0]));
        assert_eq!(children(&client.layer(&g), "/props/name"), ["first"]);

        let made = client.edit(&format!(
            "dup {f} 400,0 mode=Theme:Dark @copy : Copy\n@copy/{t} 20"
        ));
        let copy = client.layer(&made.key("copy"));
        let props = &copy["props"];
        assert_eq!(
            (&props["x"], &props["name"]),
            (&json!(400.0), &json!("Copy"))
        );
        assert_eq!(copy["modes"], json!({ "Theme": "Dark" }));
        assert_eq!(copy["children"][1]["props"]["font_size"], 20.0);
        contains(
            &made.text,
            &format!("copy {} of {f}; ID inside = old + ", made.key("copy")),
        );

        let made = client.edit("replace Big => Bigger");
        contains(&made.text, "replaced in ");
        assert_eq!(client.look("find Bigger").lines().count(), 2);
        for question in [
            "find kind=ellipse",
            &format!("find name=first in={g}"),
            "find variable=$bg",
            "find $bg",
            "find font_size=20",
            "find #1F1D1A font_size=16 kind=text",
        ] {
            let found = client.look(question);
            assert!(
                found.starts_with(|c: char| c.is_ascii_digit()),
                "{question}\n{found}"
            );
        }
        assert_eq!(client.look("find font_size=20").lines().count(), 1);
        assert_eq!(client.look("find font_size=99"), "nothing found");
    });
}

#[test]
fn copies_pages_and_styles_have_names_for_later_lines() {
    blank(|client| {
        let made = client.edit(
            "frame 0,0,200,100 @o : Orig\n text @x : one\n text 0,40 : two\n\
             textstyle 17/500 @ts : Bodyx\npage @pg : Arch\ndup @o 400,0 @cp : Cop\n\
             @x text_style=@ts",
        );
        let [o, x, cp, pg] = ["o", "x", "cp", "pg"].map(|name| made.key(name));
        let made = client.edit(&format!(
            "dup {o} 0,300 @c2\n@c2/{x} text_style=Bodyx : changed\nmove {cp} {pg}"
        ));
        let text = &client.layer(&made.key("c2"))["children"][0]["props"];
        assert_eq!(
            (&text["text"], &text["font_size"]),
            (&json!("changed"), &json!(17.0))
        );
        assert_eq!(children(&client.layer(&pg), "/props/name"), ["Cop"]);

        let made = client.edit("page : Late @lp\nframe 9,9 : Fr @lf\ntext 1,1 : mail @bob");
        assert_eq!(client.layer(&made.key("lf"))["props"]["name"], "Fr");
        assert!(made.key("lp").starts_with('p'));
        assert!(!made.text.contains("@bob"));
        let last = made.made().pop().unwrap();
        assert_eq!(client.layer(&last)["props"]["text"], "mail @bob");
    });
}

#[test]
fn a_replaced_text_in_a_component_reaches_its_instances() {
    blank(|client| {
        let made = client.edit(
            "frame @c : C\n text @t : Old\ncomponent @c\ninstance @c 200,0 @same\n\
             instance @c 400,0 @own\n @t : Old and own\nreplace Old => New",
        );
        let says = |name: &str| {
            let layer = client.layer(&made.key(name));
            layer["children"][0]["props"]["text"].clone()
        };
        assert_eq!(
            [says("c"), says("same"), says("own")],
            ["New", "New", "New and own"]
        );
        // The first instance still follows its component.
        client.edit(&format!("{} : Newer", made.key("t")));
        assert_eq!([says("same"), says("own")], ["Newer", "New and own"]);
    });
}

#[test]
fn look_answers_every_question() {
    blank(|client| {
        let made = client.edit(
            "frame 0,0,300,200 #FFF @f : F\n text 10,10 #EEE : weak\n frame 200,10 : Drawing\n  \
             file Mark.svg\n  file Mark.svg\n text 10,50 14 : Zeile\\neins",
        );
        let f = made.key("f");
        contains(&made.text, "contrast 1.");
        let checked = client.edit(&format!("{} opacity=0.9\ncheck {f}", made.made()[1]));
        assert_eq!(
            checked.text.matches(": weak").count(),
            1,
            "{}",
            checked.text
        );
        let native = json!({ "id": f, "format": "svg" });
        let native = call(client, "export_layer", native);
        assert_eq!(
            client.look(&format!("svg {f}")),
            native["content"].as_str().unwrap()
        );
        contains(&client.look(&format!("css {f}")), "width");
        contains(&client.look("status"), "DraftNook ");
        assert_eq!(client.look("selection"), "nothing selected");
        contains(
            &client.look("help"),
            "topics: components variables prototype more",
        );
        contains(
            &client.look("help variables\nstatus"),
            "vars Theme Light,Dark",
        );
        client.edit(&format!("flow {f} : Main"));
        contains(&client.look("pages"), &format!("flow {f}=Main"));
        client.edit(&format!("flow {f}"));
        assert!(!client.look("pages").contains("flow"));

        // Drawings are folded, and a line break does not start a new line.
        let tree = client.look(&format!("tree {f} depth=5"));
        contains(&tree, "(2 paths) : Drawing");
        contains(&tree, ": Zeile\\neins");
        contains(&client.look(&format!("tree {f} depth=5 paths")), " path ");
        contains(&client.look(&format!("check {f}")), "contrast");

        for question in [
            "shot",
            &format!("shot {f}"),
            &format!("shot {f} 0,0,50,50 scale=2"),
        ] {
            let reply = client.script("look", json!({ "q": question }));
            assert_eq!((reply.is_error, reply.pictures), (false, 1), "{question}");
        }
        let reply = client.script(
            "look",
            json!({ "q": "status\nnonsense\ntree 999\npages x=1" }),
        );
        assert!(reply.is_error);
        contains(&reply.text, "DraftNook ");
        contains(
            &reply.text,
            "error: there is no query \"nonsense\". Use status",
        );
        contains(
            &reply.text,
            "error: There is no layer \"999\". Look at the tree.",
        );
        contains(&reply.text, "error: unknown option x");
    });
}

#[test]
fn long_lists_say_how_to_go_on() {
    blank(|client| {
        let rows = |count: usize| "* 1\n".repeat(count);
        client.edit(&format!("rect $1,0 : R\n{}", rows(200)));
        let first = client.look("tree");
        assert_eq!(first.lines().last(), Some(" more: skip=150"));
        assert_eq!(client.look("tree skip=150").lines().count(), 51);
        let found = client.look("find kind=rect");
        assert_eq!(found.lines().last(), Some("more: skip=150"));
        assert_eq!(client.look("find kind=rect skip=150").lines().count(), 50);
    });
}

#[test]
fn looks_that_repeat_are_written_once() {
    blank(|client| {
        let made = client.edit(
            "frame 0,0,300,200 @f : F\n text 1,$1 14/500 #52647A : $2\n * 1|a\n * 20|b\n * 40|c",
        );
        let tree = client.look(&format!("tree {}", made.key("f")));
        assert_eq!(tree.lines().next(), Some(".t1 #52647A 14/500"));
        assert_eq!(tree.matches(" .t1 : ").count(), 3);
        // The answer is a script again.
        let line = tree.lines().nth(2).unwrap().trim();
        let style = tree.lines().next().unwrap();
        client.edit(&format!("{style}\n{line} and more"));
        contains(&client.look("find more"), "a and more");
    });
}

#[test]
fn one_mistake_stops_nothing_else() {
    blank(|client| {
        let text = client.edit("text : q").made().remove(0);
        let answer = client.wrong(&format!("{text} 20/400\n999999 #FFF\n{text} opacity=0.5"));
        let props = &client.layer(&text)["props"];
        assert_eq!(
            (&props["font_size"], &props["opacity"]),
            (&json!(20.0), &json!(0.5))
        );
        contains(&answer, "line 2 failed: There is no layer \"999999\"");
        contains(
            &answer,
            "all other lines applied; send only the corrected ones\nok",
        );

        let answer = client.wrong(
            "frame @z : Z\n text : ok\nrect 1,2 : A\n rect : b\nrect 5,5 : fine\nshot @z\n rect : q",
        );
        contains(
            &answer,
            "line 4 failed: rect cannot contain layers; check the indentation",
        );
        contains(&answer, "send the block of lines 3-4 again");
        contains(&answer, "line 7 failed: \"shot\" takes no indented lines");
        contains(&answer, "(IDs instead of @keys)");
        client.edit("undo 1");
        assert_eq!(client.look("find kind=rect"), "nothing found");

        // The names of the agent, and no names of tools that it does not have.
        let answer = client.wrong("frame @card : Card\nvariants : X\n @card A=1");
        contains(&answer, "line 2 failed: variants: a set needs at least two");
        contains(
            &answer,
            "turns the layers 12 and 13 into the variants of one set",
        );
        let answer = client.wrong("text @label : x\ninstance @label");
        contains(&answer, "Look at the components.");
    });
}

#[test]
fn all_or_nothing_means_it() {
    blank(|client| {
        let frame = client.edit("frame 0,0,9,9 : F").made().remove(0);
        let before = client.layer(&frame);
        let script = format!("all_or_nothing\n{frame} #00F\nrect : x\n{frame} align_x=middle");
        let answer = client.wrong(&script);
        assert!(
            answer.starts_with("nothing applied\nline 4 failed: align_x=middle: "),
            "{answer}"
        );
        contains(&answer, "`start`, `center`, `end`");
        assert_eq!(client.layer(&frame), before);
        assert_eq!(client.look("find kind=rect"), "nothing found");
    });
}

#[test]
fn mistakes_change_nothing_and_are_explained() {
    blank(|client| {
        client.edit("rect 0,0 @r : R\nvars Theme\n ink #132E45");
        let before = client.look("tree\nvars\npages");
        for (script, expected) in [
            ("text 1,2 q=14", "a text needs \" : content\""),
            ("rect 1,2,3,4 roundness=3 : q", "unknown prop roundness"),
            ("frme 1,2 : q", "there is no command or kind \"frme\""),
            ("1 $nope", "there is no variable $nope. Known: $ink"),
            ("rect : a\n rect : b", "rect cannot contain layers"),
            ("1 : a\n text : b", "to add layers inside, use \"in ID\""),
            ("component 999999", "There is no layer \"999999\""),
            ("text .zz : a", "there is no style .zz"),
            ("text \"a : b", "a quote is not closed"),
            ("* a|b", "needs a block with $1"),
            (
                "rect $1\n* 1\n  text : a",
                "a line with \"*\" only has values",
            ),
            ("@x #FFF", "@x is not defined above"),
            ("1", "nothing to change"),
            ("1 gap", "expected"),
            ("1 x=$ink", "x cannot follow a variable"),
            ("1 1,2,3,4,5", "use x,y or x,y,width,height"),
            ("1 blur=a", "blur=a: use "),
            (
                "in 1\n rect : a",
                "only frames, groups and sections can hold layers",
            ),
            ("in 1", "use: in ID [index]"),
            ("move 1", "use: move ID,ID PARENT [index]"),
            ("delete", "use: delete ID,ID"),
            ("undo x", "use: undo [n]"),
            ("rect : a\nundo", "undo takes back earlier scripts"),
            ("replace a", "use: replace OLD => NEW"),
            ("replace a => b", "no text contains \"a\""),
            ("replace #F00 => #0F0", "nothing has #F00"),
            ("vars Theme\n a 1|2", "2 values but 1 modes"),
            ("vars Theme\n a", "a variable needs a value"),
            ("on 1 click nowhere", "unknown variant `nowhere`"),
            ("on 1 click navigate", "navigate: something is missing"),
            ("chart line 0,0 values=1,2", "a chart needs a color"),
            ("page #FFF", "a new page needs \" : name\""),
            ("p0 rotation=3", "a page only takes"),
            ("svg 0,0 nothing", "use: svg x,y name=N <svg ...>"),
            ("file Mark.svg", "dir: expected an absolute asset directory"),
            ("image \"a.png\" : a", "must be an absolute path"),
        ] {
            let answer = client.wrong(&format!("{script}\n"));
            contains(&answer, expected);
            contains(&answer, "line ");
        }
        // One of them had a good line.
        client.edit("undo 1");
        assert_eq!(client.look("tree\nvars\npages"), before);
    });
}

#[test]
fn everything_can_be_deleted_and_comes_back() {
    let editor = blank(|client| {
        let made = client.edit(
            "vars Theme Light,Dark\n bg #FFF|#000\ntextstyle 20/700 @s : title\nframe $bg @f : F\n \
             text text_style=@s : a",
        );
        let made = client.edit(&format!(
            "delete $bg {}\ndelete {}",
            made.key("s"),
            made.key("f")
        ));
        contains(&made.text, "bg was used by 1 layer, which keep");
        assert!(items(client, "list_variables").is_empty());
        client.edit("undo 1");
        assert_eq!(items(client, "list_variables").len(), 1);
        assert_eq!(items(client, "list_styles").len(), 1);
        contains(&client.look("find name=F"), "frame");
        client.edit("delete Theme");
        assert!(items(client, "list_variables").is_empty());
        let answer = client.edit("undo 9");
        contains(&answer.text, "undid 2, and the rest is not from you");
        contains(
            &client.wrong("undo"),
            "The last change is not from an agent",
        );
    });
    assert_eq!(editor.document().nodes().count(), 0);
}

/// The same screen from a script and from `create_scene`.
#[test]
fn a_whole_screen_is_the_same() {
    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/mcp-benchmark");
    let read = |file: &str| std::fs::read_to_string(format!("{example}/{file}")).unwrap();
    let (script, scene) = (read("scene.txt"), read("scene.json"));
    blank(|client| {
        let made = client.edit(&script).made();
        let mut scene: Value = serde_json::from_str(&scene).unwrap();
        scene["dir"] = format!("{example}/assets").into();
        let native = call(client, "create_scene", scene);
        let native = native["ids"][0].as_str().unwrap();
        let [script, native] = [&made[0], native].map(|id| without_ids(client.layer(id)));
        assert_eq!(script, native);
        // All layers have been compared.
        assert_eq!(script.to_string().matches("\"kind\"").count(), 103);
    });
}

#[test]
fn agents_see_two_small_tools() {
    blank(|client| {
        let tools = client.rpc("/mcp/script", "tools/list", &json!({}));
        let tools = tools["tools"].as_array().unwrap();
        let names: Vec<_> = tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["edit", "look"]);
        for tool in tools {
            // Clients cut longer ones.
            assert!(tool["inputSchema"].to_string().len() < 5000);
            let fields = tool["inputSchema"]["properties"].as_object().unwrap();
            let texts = fields
                .values()
                .chain([tool])
                .map(|field| &field["description"]);
            assert!(
                texts
                    .into_iter()
                    .all(|text| text.as_str().unwrap().len() < 4096)
            );
        }
        assert_eq!(tools[0]["annotations"]["destructiveHint"], true);
        assert_eq!(tools[1]["annotations"]["readOnlyHint"], true);
        for path in ["/mcp", "/mcp/agent", "/mcp/scene"] {
            let others = client.rpc(path, "tools/list", &json!({}));
            let others = others["tools"].as_array().unwrap();
            assert!(
                !others
                    .iter()
                    .any(|tool| tool["name"] == "look" || tool["name"] == "edit")
            );
        }
        assert!(
            client
                .call_at("/mcp/script", "delete_layers", json!({ "ids": ["1"] }))
                .is_err()
        );
    });
}

/// The example in the description is the first thing that an agent copies.
#[test]
fn the_examples_in_the_texts_work() {
    blank(|client| {
        let tools = client.rpc("/mcp/script", "tools/list", &json!({}));
        let text = tools["tools"][0]["inputSchema"]["properties"]["script"]["description"].clone();
        let text = text.as_str().unwrap();
        let example = text
            .split("Example:\n")
            .nth(1)
            .unwrap()
            .split("\n12,13 ")
            .next()
            .unwrap();
        let made = client.edit(example);
        assert_eq!(made.made().len(), 9);
        // Those for the variables build on each other as well.
        let help = client.look("help variables");
        let example: Vec<_> = help.lines().skip(1).take(2).collect();
        client.edit(&format!("vars Theme Light,Dark\n{}", example.join("\n")));
        contains(&client.look("vars"), "space/card 16|12");
    });
}
