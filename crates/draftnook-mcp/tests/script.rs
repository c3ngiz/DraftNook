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
component @a description=First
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
        contains(&lines, "variant of Toggle : State=On");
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
        contains(&made.text, ", files ");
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
        contains(&text, "line 3 skipped: ");
        contains(&text, "its place is: in ");
        contains(&text, "all else ok ");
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
        contains(&made.text, "\n@copy: IDs +");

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
        contains(&made.text, "low contrast: 2 1.2<4.5");
        let checked = client.edit(&format!("{} opacity=0.9\ncheck {f}", made.made()[1]));
        assert_eq!(
            checked.text.matches("low contrast").count(),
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
        contains(&client.look("help"), "component prop variants instance");
        contains(&client.look("help chart"), "chart line|area|bars");
        contains(&client.look("help padding"), "gap padding=8 or v,h");
        contains(&client.look("help nonsense"), "help WORD: ");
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
        contains(&client.look(&format!("check {f}")), "low contrast: ");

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
        client.edit(&format!("rect 1,0 : R\n{}", rows(200).replace('1', "")));
        let first = client.look("tree p0 depth=1");
        assert_eq!(first.lines().last(), Some(" more: skip=150"));
        // One line for the page, one that all have, one for each, and one that explains them.
        assert_eq!(client.look("tree p0 skip=150").lines().count(), 53);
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
        let f = made.key("f");
        assert_eq!(
            client.look(&format!("tree {f} depth=2")),
            format!(
                "(rows below a block: 2|a|b = layer 2, $1=a, $2=b)\n{f} frame 0,0,300,200 : F\n \
                     text 1,$1 #52647A 14/500 : $2\n2|1|a\n3|20|b\n4|40|c"
            )
        );
        // Different ones use styles, and are a script again.
        client.edit(&format!(
            "in {f}\n ellipse 5,5,9,9 #52647A stroke=#132E45,2\n text 9,9 20/700 #52647A \
             font=Arial : Long\n rect 9,5,9,9 #52647A stroke=#132E45,2\n text 9,40 20/700 \
             #52647A font=Arial : Longer\n star 9,5,9,9 #52647A stroke=#132E45,2\n text 20,40 \
             20/700 #52647A font=Arial : Longest"
        ));
        let tree = client.look(&format!("tree {f} depth=2"));
        let styles: Vec<_> = tree.lines().filter(|line| line.starts_with('.')).collect();
        assert!(!styles.is_empty(), "{tree}");
        let line = tree
            .lines()
            .find(|line| line.ends_with(": Longer"))
            .unwrap()
            .trim();
        client.edit(&format!("{}\n{line} and more", styles.join("\n")));
        contains(&client.look("find more"), "Longer and more");
    });
}

/// Agents only read what is different from the component, and can still name each layer.
#[test]
fn instances_are_short_and_can_be_changed_inside() {
    blank(|client| {
        let made = client.edit(
            "frame layout=row padding=8 #FFF @c : Button\n text @t #000 : Go\n rect @r 9x9 #F00\n\
             component @c Label=@t\nframe 0,200 layout=row @f : Row\n instance @c Label=One\n \
             instance @c Label=Two\n  @r #0F0",
        );
        let [c, t, r, f] = ["c", "t", "r", "f"].map(|name| made.key(name));
        let tree = client.look(&format!("tree {f} depth=5"));
        let second = client.layer(&f)["children"][1]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(tree.lines().count(), 4, "{tree}");
        contains(&tree, &format!("\n {second} instance {c} Label=Two"));
        contains(&tree, &format!("\n  {second}/{r} #0F0"));
        contains(
            &client.look(&format!("tree {c} depth=2")),
            "(text=Label) : Go",
        );
        // The same short ID works everywhere.
        client.edit(&format!("{second}/{t} 20/700"));
        contains(
            &client.look(&format!("tree {f} depth=5")),
            &format!("{second}/{t} "),
        );
        contains(&client.look(&format!("tree {second}/{t}")), "20/700");
        contains(
            &client.look(&format!("tree {second} depth=2")),
            &format!("{second}/{r} rect"),
        );
        contains(&client.look("find One"), &format!("/{t} text in "));
    });
}

/// One wrong word costs this word, and one wrong line this line.
#[test]
fn mistakes_cost_as_little_as_possible() {
    blank(|client| {
        let answer = client.wrong(
            "frame 0,0,300,300 @f : F\n text 1,1 12 : a\n text 1,20 fnt=x 14 : b\n frame 9,9 : G\n  \
             rect 1,2,3,4\n   text : no\n  rect 1,2,3,4 : c\n text w=fill 1,40 : d",
        );
        let f = client.layer("1");
        assert_eq!(children(&f, "/props/name"), ["a", "b", "G", "d"]);
        assert_eq!(f["children"][1]["props"]["font_size"], 14.0);
        // Without a layout, it fills the frame around it.
        assert_eq!(f["children"][3]["props"]["width"], 298.0);
        contains(&answer, "line 3 (layer 3) done, but ");
        contains(
            &answer,
            "line 6 skipped: a rect cannot contain layers; its place is: in 5 0",
        );
        // All rows of a block have the same mistake.
        let answer = client.wrong("text 9,$1 fnt=x : A$1\n* 1\n* 2\n* 3");
        assert_eq!(answer.matches("fnt").count(), 1, "{answer}");
        contains(&answer, "(3 times)");
    });
}

#[test]
fn changes_keep_what_they_do_not_name() {
    blank(|client| {
        let made = client.edit(
            "frame 0,0,200,200 #F00 shadow=0,4,8,0,#0004 @f : F\nframe 300,0 : Two\n\
             frame 600,0 linear(0,#F00,#00F) @g : G",
        );
        let [f, g] = ["f", "g"].map(|name| made.key(name));
        client.edit(&format!("{f} blur=2"));
        let effects = client.layer(&f)["props"]["effects"].clone();
        assert_eq!(effects.as_array().unwrap().len(), 2, "{effects}");
        // Another trigger does not replace the first one.
        client.edit(&format!("on {f} click navigate {g}"));
        client.edit(&format!("on {f} key=Escape back"));
        assert_eq!(
            client.layer(&f)["interactions"].as_array().unwrap().len(),
            2
        );
        client.edit(&format!("on {f} click back"));
        let all = client.layer(&f)["interactions"].clone();
        assert_eq!(all.as_array().unwrap().len(), 2, "{all}");
        // A color is also in gradients.
        // A variant is no screen.
        let made = client.edit(
            "frame 900,0 @a : A\nframe 900,200 @b : B\nvariants : S\n @a On=1\n @b On=2\n\
             on @a click @b",
        );
        let action = client.layer(&made.key("a"))["interactions"][0]["actions"][0].clone();
        assert_eq!(action["action"], "change_to");
        client.edit("replace #F00 => #0F0");
        assert_eq!(client.look("find #F00"), "nothing found");
        contains(&client.look(&format!("tree {g}")), "#0F0@0");
        contains(&client.look("find G"), " : G");
    });
}

#[test]
fn equal_colors_follow_new_variables() {
    blank(|client| {
        let made = client.edit(
            "frame 0,0,200,200 #FFF @f : F\n text 9,9 #123 : a\n text 9,40 #456 : b\n\
             frame 300,0,20,20 #FFF : Other\nvars Theme Light,Dark apply=@f\n bg #FFF|#000\n \
             ink #123|#EEE",
        );
        contains(&made.text, "2 colors bound");
        let tree = client.look("tree depth=3");
        assert_eq!(
            (tree.matches("$bg").count(), tree.matches("$ink").count()),
            (1, 1),
            "{tree}"
        );
    });
}

#[test]
fn layers_have_names_and_ranges() {
    blank(|client| {
        client.edit(
            "frame layout=column : Stops\n text : $1\n * Stop 1\n * Stop 2\n * Stop 3\n * Stop 4",
        );
        client.edit("'Stop 1'..'Stop 3' 20/700\n'Stop 4' : End\n2..3 opacity=0.5");
        let all = client.layer("1");
        assert_eq!(children(&all, "/props/font_size")[..3], [20.0, 20.0, 20.0]);
        assert_eq!(all["children"][3]["props"]["text"], "End");
        client.edit("'Stop 1' : Same\n'Stop 2' : Same");
        contains(&client.wrong("Same #FFF"), "no command or kind");
        contains(
            &client.wrong("'Same' #FFF"),
            "2 layers are called \"Same\": 2 3",
        );
        contains(
            &client.wrong("'None' #FFF"),
            "There is no layer or text \"None\"",
        );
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
        contains(&answer, "line 2 skipped: There is no layer \"999999\"");
        contains(&answer, "all else ok; send only what is missing");

        let answer = client.wrong(
            "frame @z : Z\n text : ok\nrect 1,2 : A\n rect : b\nrect 5,5 : fine\nshot @z\n rect : q",
        );
        contains(
            &answer,
            "line 4 skipped: a rect cannot contain layers; its place is: in ",
        );
        contains(&answer, "line 7 skipped: \"shot\" takes no indented lines");
        contains(&answer, ", with IDs instead of @names");
        client.edit("undo 1");
        assert_eq!(client.look("find kind=rect"), "nothing found");

        // The names of the agent, and no names of tools that it does not have.
        let answer = client.wrong("frame @card : Card\nvariants : X\n @card A=1");
        contains(
            &answer,
            "line 2 skipped: variants: a set needs at least two",
        );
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
        let script =
            format!("all_or_nothing\n{frame} #00F\nrect : x\n{frame} layout=row align_x=over");
        let answer = client.wrong(&script);
        assert!(
            answer.starts_with("nothing applied\nline 4 align_x=over: "),
            "{answer}"
        );
        contains(&answer, "use start|center|end");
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
            (
                "all_or_nothing\nrect : a\n rect : b",
                "a rect cannot contain layers",
            ),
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
            ("rect : a\nundo", "undo takes back a whole earlier script"),
            ("replace a", "use: replace OLD => NEW"),
            ("replace zz => b", "no text contains \"zz\""),
            ("replace #F00 => #0F0", "nothing has #F00"),
            ("vars Theme\n a 1|2", "2 values but 1 modes"),
            ("vars Theme\n a", "a variable needs a value"),
            ("on 1 click nowhere", "nowhere: use navigate|back|"),
            ("on 1 click navigate", "navigate: something is missing"),
            ("page #FFF", "a new page needs \" : name\""),
            ("p0 rotation=3", "a page only takes"),
            ("svg 0,0 nothing", "use: svg x,y name=N <svg ...>"),
            ("file Mark.svg", "dir: expected an absolute asset directory"),
            ("image \"a.png\" : a", "must be an absolute path"),
        ] {
            let answer = client.wrong(&format!("{script}\n"));
            contains(&answer, expected);
            contains(&answer, "line ");
            // Some of them had good lines or words.
            if answer.contains("all else ok") {
                client.edit("undo 1");
            }
            assert_eq!(
                client.look("tree\nvars\npages"),
                before,
                "{script}\n{answer}"
            );
        }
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
            assert!(tool["description"].as_str().unwrap().len() < 4096);
        }
        assert!(
            tools[0]["annotations"].is_null(),
            "the default is that it can destroy something"
        );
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
    let example = |client: &Client| {
        let tools = client.rpc("/mcp/script", "tools/list", &json!({}));
        let text = tools["tools"][0]["description"].as_str().unwrap();
        let example = text.split("Example:\n").nth(1).unwrap();
        let example = example.split("\nLayers: ID").next().unwrap();
        // The folder is not a real one.
        let (new, changes) = example.split_once("\n13,").unwrap();
        let new = new.split_once('\n').unwrap().1;
        (new.replace("Logo", "Mark"), format!("13,{changes}"))
    };
    blank(|client| {
        let made = client.edit(&example(client).0);
        assert_eq!(made.made().len(), 8);
        assert_eq!(client.look("find 08:33").lines().count(), 1);
    });
    blank(|client| {
        // With the same IDs as in the example.
        client.edit(&format!(
            "{}frame : Card\n text : Rome\n text 14 : b\nframe layout=column : Stops\n \
             text : $1\n * Stop 1\n * Stop 2\n * Stop 3\nrect : R\nframe layout=row : Row\n\
             frame : On\nframe : Off",
            "rect : R\n".repeat(11)
        ));
        let made = client.edit(&example(client).1);
        let buttons = client.layer("20");
        assert_eq!(children(&buttons, "/values/Label"), ["Save", "Cancel"]);
        assert_eq!(made.made().len(), 2, "{}", made.text);
        assert_eq!(client.layer("17")["props"]["font_size"], 18.0);
        assert_eq!(
            client.layer("12")["interactions"][0]["actions"][0]["target"],
            made.key("new")
        );
        // Those for the variables build on each other as well.
        let help = client.look("help variables");
        let example: Vec<_> = help.lines().skip(1).take(2).collect();
        client.edit(&format!("vars Theme Light,Dark\n{}", example.join("\n")));
        contains(&client.look("vars"), "space/card 16|12");
    });
}

#[test]
fn places_and_names_can_be_written_in_other_ways() {
    blank(|client| {
        let made = client.edit(
            "frame 0,0,300,200 @box : Box\nrect 0,0,9,9 : First\nframe 1,2,30,40 in=box @a : A\n \
             0,0 : Stop 1\nrect 0,0,9,9 : Last\nreplace 'Stop 1' => New stop\nframe 0,0 in=p0 @b : B",
        );
        let shown = client.layer(&made.key("box"));
        assert_eq!(children(&shown, "/props/name"), ["A"]);
        let outline = client.look("tree");
        let places = ["Box", "First", "Last", "6 B"].map(|name| outline.find(name).unwrap());
        assert!(places.is_sorted(), "{outline}");
        contains(&outline, "New stop");
        contains(&client.wrong("frame 0,0 in=99 : C"), "99");
    });
}

/// Half of the agents write this for a centered text.
#[test]
fn filling_works_without_a_layout() {
    blank(|client| {
        let made = client.edit(
            "frame 0,0,320,200 #FFF @f : F\n 0,88 w=fill align=center @a : Saved\n \
             24,20 w=fill h=40 #DDD @b : B\n  4,4 w=fill h=fill #EEE @c : C\nrect 5,5,9,9 @r : R",
        );
        let size = |key: &str| {
            let props = client.layer(&made.key(key))["props"].take();
            [&props["width"], &props["height"]].map(|side| side.as_f64().unwrap_or(-1.0))
        };
        assert_eq!(size("a")[0], 320.0);
        assert_eq!((size("b"), size("c")), ([272.0, 40.0], [264.0, 32.0]));
        client.edit(&format!("{} w=fill", made.key("c")));
        client.edit(&format!("{} x=30 w=fill", made.key("b")));
        assert_eq!((size("c")[0], size("b")[0]), (264.0, 260.0));
        contains(
            &client.wrong(&format!("{} w=fill", made.key("r"))),
            "no layout",
        );

        let copy = client.edit(&format!(
            "dup {} +400,0 @g : G\nrename {} Two words",
            made.key("f"),
            made.key("r")
        ));
        assert_eq!(client.layer(&copy.key("g"))["props"]["x"], 400.0);
        assert_eq!(client.layer(&made.key("r"))["props"]["name"], "Two words");
    });
}

#[test]
fn the_same_problem_is_told_once() {
    blank(|client| {
        let made =
            client.edit("frame 0,0,60,300 #FFF @f : F\n 40,0+30 : Long text $1\n * a\n * b\n * c");
        let id: u64 = made.key("f").parse().unwrap();
        let wanted = format!("{}-{} text_cut_off by={id}", id + 1, id + 3);
        assert_eq!(
            made.text.matches("text_cut_off").count(),
            1,
            "{}",
            made.text
        );
        contains(&made.text, &wanted);
    });
}

#[test]
fn charts_can_be_written_in_many_ways() {
    blank(|client| {
        let made = client.edit(
            "frame 0,0,400,900 @f : Two words\n 16,20,300,80 chart line 3,8,5 @a : A\n \
             chart line 16,120,300,80 : 3,8,5\n chart in=1 bars 16,220,300,80 type=bars data=3,8,5\n \
             chart 16,320,300,80 3,8,5\n chart 3,8,5,12,9,14\n 24,500 svg <svg width=\"9\" \
             height=\"9\"><path d=\"M0 0h9v9z\"/></svg>",
        );
        assert!(made.text.starts_with("ok"), "{}", made.text);
        let frame = client.layer(&made.key("f"));
        assert_eq!(frame["children"].as_array().unwrap().len(), 6);
        let a = client.layer(&made.key("a"));
        assert_eq!(a["props"]["name"], "A");
        assert_eq!(a["props"]["y"], 20.0);
        contains(&client.wrong("chart line 0,0,90,90"), "values are missing");

        // A name with spaces after `in=`, and the same words as a part of the new text.
        client.edit("in 'Two words'\n 0,0 14 : old one");
        client.edit("replace old one => new one in='Two words'");
        assert!(client.look("find new one").contains("new one"));
        client.edit("replace new one => is in=no layer");
        contains(&client.look("find no layer"), "is in=no layer");
        client.edit("frame 500,0,9,9 #123456 @a : X\nframe 600,0,9,9 #123456 @b : Y");
        let ids = client.look("find #123456");
        let ids: Vec<_> = ids
            .lines()
            .map(|line| line.split(' ').next().unwrap())
            .collect();
        let bound = client.edit(&format!(
            "vars Theme Light bind_colors={}\n bg #123456",
            ids.join(",")
        ));
        assert_eq!(
            bound.text.matches("1 colors bound").count(),
            2,
            "{}",
            bound.text
        );
    });
}

/// Blind tests have shown these: agents write them without reading any help.
#[test]
fn hasty_words_are_understood() {
    blank(|client| {
        let made = client.edit(
            "frame 0,0,300,200 layout=col gap=8 @a : A\n w=fill layout=col padding=4 : B\n  \
             text 14 lh=20 : Hello\ncomponent @a Value='Hello'\npage Drafts\nframe 400,0 @c : C",
        );
        let (a, c) = (made.key("a"), made.key("c"));
        assert_eq!(client.layer(&a)["props"]["layout"], "column");

        let changed = client.edit(&format!(
            "in {c}\n instance {a} 0|50,0 Value=10 %|4\nmove {c} Drafts\nhelp delete"
        ));
        assert!(changed.text.contains("delete ID,ID"), "{}", changed.text);
        let tree = client.look(&format!("tree {c} depth=3"));
        assert!(tree.contains("\"10 %\"") && tree.contains("|4"), "{tree}");

        let outline = client.look("tree");
        assert!(outline.contains("p0 : "), "{outline}");
        assert!(outline.contains(&format!("{a} component A")), "{outline}");
        assert!(outline.contains(" : Drafts (1 layers)"), "{outline}");
        // The name of a layer needs no quotes, and a layer comes before its own text.
        client.edit("frame 0,900,90,30 : Show ticket\n 0,0 : Show ticket");
        assert!(
            client
                .look("tree Show ticket")
                .contains("frame 0,900,90,30")
        );
        let made = client.edit(&format!("in {a}\n w=fill,3 #DDD @line : Line"));
        let line = client.layer(&made.key("line"));
        assert_eq!(line["kind"], "rectangle");
        assert_eq!(
            (&line["props"]["width_mode"], &line["props"]["height"]),
            (&json!("fill"), &json!(3.0))
        );
        client.edit(&format!("component {c}\n{a} opacity=90"));
        assert_eq!(client.layer(&a)["props"]["opacity"], 0.9);
        let two = client.edit(&format!("instance {c} 14,52|26,53"));
        let places = two.made().into_iter().map(|id| {
            let props = client.layer(&id)["props"].clone();
            (props["x"].as_f64(), props["y"].as_f64())
        });
        assert_eq!(
            places.collect::<Vec<_>>(),
            [(Some(14.0), Some(52.0)), (Some(26.0), Some(53.0))]
        );
        let kinds = client.wrong(&format!("on {a} click {c} slide/push right 300ms"));
        contains(&kinds, "use one of slide, push, move, dissolve");
        // The names of a script come before those of the kinds.
        let made = client.edit(".line #112233\nframe 0,1200 @f : F\n 0,5,9,1 line @own");
        assert_eq!(client.layer(&made.key("own"))["kind"], "rectangle");
        // Two pairs are a place and a size, a kind can come late, and 700 is bold.
        let made = client.edit(&format!(
            "in @{c}\n 1,2 30,40 #FFF @one\n 3,4 frame 50,60 @two : Two\n 5,6 700 @bold : B"
        ));
        let one = client.layer(&made.key("one"))["props"].clone();
        assert_eq!((&one["x"], &one["width"]), (&json!(1.0), &json!(30.0)));
        let two = client.layer(&made.key("two"));
        assert_eq!(
            (&two["kind"], &two["props"]["height"]),
            (&json!("frame"), &json!(60.0))
        );
        let bold = client.layer(&made.key("bold"));
        assert_eq!(bold["props"]["font_weight"], 700);
        let odd = client.wrong(&format!(
            "in {c}\n label 16/600 #FFF : Sign in\n{c} fill=gradient"
        ));
        contains(&odd, "cannot read \"label\"");
        contains(&odd, "linear(180,#FFF,#000)");
        client.edit("vars Space space/card=16");
        contains(&client.look("vars"), "space/card 16");
        let copy = client.edit(&format!(
            "dup {c} 0,300 @copy\n@copy/'Sign in' /700 Inter : New\n\
             textstyle Inter 16/500 lh=24 : Body\nchart 0,900,90,40 line 3,5,8,2,9 : T"
        ));
        let new = client.look(&format!("tree {}", copy.key("copy")));
        assert!(new.contains(" New"), "{new}");
        // The description does not show these, because agents know them from CSS.
        let wanted = "linear(180,#FFF,#E8F3EE) shadow=0,8,24,0,#00000022";
        for css in [
            wanted,
            "fill=linear-gradient(180deg,#FFF,#E8F3EE) box-shadow=0 8px 24px #00000022",
            "linear-gradient(180deg, #FFF 0%, #E8F3EE 100%) shadow=0,8,24,#00000022",
            "linear-gradient(to bottom, #FFF, #E8F3EE) drop-shadow=0,8,24,#00000022",
            "linear(#FFF,#E8F3EE) shadow=0,8,24,0,#00000022",
        ] {
            client.edit(&format!("{a} #F00 shadow=none"));
            client.edit(&format!("{a} {css}"));
            let props = client.layer(&a)["props"].clone();
            client.edit(&format!("{a} {wanted}"));
            assert_eq!(props, client.layer(&a)["props"], "{css}");
        }
        client.edit(&format!("{} font_size=400 400", made.key("bold")));
        assert!(
            client
                .look(&format!("tree {}", made.key("bold")))
                .contains("font_size=400")
        );

        let first = client.edit(&format!(
            "svg 0,0 in={a} <svg width=\"9\" height=\"9\"><path d=\"M1 1v5h5z\"/></svg>"
        ));
        assert!(
            first.text.contains("index=0 puts it first"),
            "{}",
            first.text
        );
        assert_eq!(
            client
                .look("help stroke\nhelp stroke\nhelp radius")
                .lines()
                .count(),
            1
        );
        client.edit(&format!("dup {c} page=Drafts\ndel {c}"));
        assert!(client.look("tree").contains(" : Drafts (2 layers)"));
    });
}

#[test]
fn the_outline_has_every_id_and_no_properties() {
    blank(|client| {
        let made = client.edit(
            "frame 0,0,300,200 #FFF @card : Card\n 8,8 16/600 : Title | more\n \
             frame 0,40,300,20 @row : Row\n  0,0 : Left\n  60,0 : Right\n rect 0,90,9,9 : Dot",
        );
        let id: u64 = made.key("card").parse().expect("an ID");
        let [title, row, left, right, dot] = [1, 2, 3, 4, 5].map(|step| id + step);
        assert_eq!(
            client.look("tree").lines().skip(1).collect::<Vec<_>>(),
            [
                format!("{id} Card"),
                format!(" {title} Title | more"),
                format!(" {row} Row ({left} Left | {right} Right)"),
                format!(" {dot} Dot"),
            ]
        );
    });
}

#[test]
fn files_take_size_and_props() {
    let dir = std::env::temp_dir().join(format!("draftnook-file-props-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let img = image::RgbaImage::from_pixel(4, 2, image::Rgba([20, 120, 200, 255]));
    img.save(dir.join("cover.png")).unwrap();
    img.save(dir.join("a b.png")).unwrap();

    blank(|client| {
        let dir_line = format!("dir \"{}\"", dir.display());
        let made = client.edit(&format!(
            "{dir_line}\n\
             frame 0,0,200,100 @box : Box\n \
              cover.png 0,0,84,48 opacity=0.75 radius=6 @thumb : Cover\n \
              cover.png 10,20 w=40 @scaled\n \
              file \"a b.png\" 0,0,60,30 opacity=0.5 @spaced : Spaced\n \
              cover.png 10,10 w=fill h=40 @filled"
        ));
        let made_svg = client.edit("Mark.svg 5,6,32,32 opacity=0.8 @svg : Logo");

        let thumb = &client.layer(&made.key("thumb"))["props"];
        assert_eq!(
            (
                &thumb["width"],
                &thumb["height"],
                &thumb["opacity"],
                &thumb["radius"]
            ),
            (&json!(84.0), &json!(48.0), &json!(0.75), &json!(6.0))
        );

        let scaled = &client.layer(&made.key("scaled"))["props"];
        assert_eq!(
            (
                &scaled["x"],
                &scaled["y"],
                &scaled["width"],
                &scaled["height"]
            ),
            (&json!(10.0), &json!(20.0), &json!(40.0), &json!(20.0))
        );

        let spaced = &client.layer(&made.key("spaced"))["props"];
        assert_eq!(
            (
                &spaced["name"],
                &spaced["width"],
                &spaced["height"],
                &spaced["opacity"]
            ),
            (&json!("Spaced"), &json!(60.0), &json!(30.0), &json!(0.5))
        );

        let filled = &client.layer(&made.key("filled"))["props"];
        assert_eq!(
            (&filled["width"], &filled["height"]),
            (&json!(180.0), &json!(40.0))
        );

        let svg = &client.layer(&made_svg.key("svg"))["props"];
        assert_eq!(
            (
                &svg["x"],
                &svg["y"],
                &svg["width"],
                &svg["height"],
                &svg["opacity"]
            ),
            (
                &json!(5.0),
                &json!(6.0),
                &json!(32.0),
                &json!(32.0),
                &json!(0.8)
            )
        );

        // Partial unknown prop keeps the placed file and names its layer.
        let reply = client.wrong(&format!(
            "{dir_line}\ncover.png 0,0,40,20 boguss=1 @partial"
        ));
        contains(&reply, "line 2 (layer ");
        contains(&reply, ") done, but unknown prop boguss");
        let partial_id = reply
            .split("@partial=")
            .nth(1)
            .unwrap()
            .split([';', '\n', ' '])
            .next()
            .unwrap();
        assert_eq!(client.layer(partial_id)["props"]["width"], 40.0);

        // A file cannot hold indented child layers.
        let nested = client.wrong(&format!("{dir_line}\ncover.png 0,0\n rect : bad"));
        contains(&nested, "a file cannot contain layers");
    });

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn repeated_mistakes_across_lines_are_grouped() {
    blank(|client| {
        // Distinct lines with the same partial-prop fault print the cause once and keep all layer IDs.
        let answer = client.wrong(
            "frame 0,0,300,300 @f : F\n \
             rect 0,0,10,10 roundness=4 : A\n \
             rect 20,0,10,10 roundness=4 : B\n \
             rect 40,0,10,10 roundness=4 : C",
        );
        assert_eq!(
            answer.matches("unknown prop roundness").count(),
            1,
            "{answer}"
        );
        contains(&answer, "lines 2..4 (layers ");
        contains(&answer, ") done, but unknown prop roundness");

        // Distinct skipped lines across different parents print the cause once and list each place.
        let answer = client.wrong(
            "frame 0,0,100,100 @a : A\n \
             rect 0,0,10,10 : r1\n  \
              text : no1\n\
             frame 200,0,100,100 @b : B\n \
             rect 0,0,10,10 : r2\n  \
              text : no2",
        );
        assert_eq!(
            answer.matches("a rect cannot contain layers").count(),
            1,
            "{answer}"
        );
        contains(&answer, "lines 3, 6 skipped: a rect cannot contain layers");
        contains(&answer, "\n places: line 3: in ");
        contains(&answer, "; line 6: in ");

        // Distinct skipped lines at the same parent/index collapse to one line with `its place is`.
        let answer = client.wrong(
            "frame 0,0,100,100 : F\n \
             rect 0,0,10,10 : R\n  \
              text : no1\n  \
              text : no2",
        );
        assert_eq!(
            answer.matches("a rect cannot contain layers").count(),
            1,
            "{answer}"
        );
        contains(
            &answer,
            "lines 3, 4 skipped: a rect cannot contain layers; its place is: in ",
        );

        // Undone (`all_or_nothing`) repeated faults also group cleanly.
        let answer = client.wrong(
            "all_or_nothing\n\
             rect 0,0,10,10 roundness=4 : A\n\
             rect 20,0,10,10 roundness=4 : B",
        );
        assert_eq!(
            answer.matches("unknown prop roundness").count(),
            1,
            "{answer}"
        );
        contains(
            &answer,
            "nothing applied\nlines 2, 3: unknown prop roundness",
        );

        // Identical creation errors on differently named layers group across lines and `*` rows.
        let answer = client.wrong(
            "frame 0,0,100,100 : Hold\n \
             frame 0,0,10,10 points=5 : First\n \
             frame 20,0,10,10 points=5 : Second",
        );
        assert_eq!(answer.matches("points:").count(), 1, "{answer}");
        contains(&answer, "lines 2, 3 skipped: points:");

        let answer = client.wrong("frame 0,0,10,10 points=5 : $1\n* One\n* Two\n* Three");
        assert_eq!(answer.matches("points:").count(), 1, "{answer}");
        contains(&answer, "(3 times)");
    });
}

#[test]
fn layout_props_imply_a_row_layout_on_frames() {
    blank(|client| {
        let made = client.edit(
            "frame #242424 radius=6 padding=2,8 @pill : Pill\n \
              text 12/600 #EDEDED : 4\n\
             frame 0,40,120,40 @plain : Plain",
        );
        let pill = &client.layer(&made.key("pill"))["props"];
        assert_eq!(
            (&pill["layout"], &pill["padding"]),
            (&json!("row"), &json!([2.0, 8.0, 2.0, 8.0]))
        );

        let plain = made.key("plain");
        client.edit(&format!("{plain} padding=6 gap=4"));
        let updated = &client.layer(&plain)["props"];
        assert_eq!(
            (&updated["layout"], &updated["gap"]),
            (&json!("row"), &json!(4.0))
        );

        // Explicit `layout=none` with padding is still rejected.
        let rejected = client.wrong("frame layout=none padding=8 : Bad");
        contains(&rejected, "need a layout");
    });
}
