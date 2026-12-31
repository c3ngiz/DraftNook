//! The short texts of the tools on `/mcp/agent`. Agents have all of them in their context, so
//! each one is a single sentence. It also names the fields of nested objects, so that nobody has
//! to ask `describe_tool` for a normal request.

/// The tool, what it does, and what its nested fields look like.
type Text = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// `None` for tools whose full description starts with a sentence that is short enough.
pub(crate) fn text(tool: &str) -> Option<&'static Text> {
    TEXTS.iter().find(|(name, ..)| *name == tool)
}

const TEXTS: &[Text] = &[
    (
        "add_image",
        "Add a PNG, JPG or WebP (absolute local path or Base64 data, max 10 MB) as a rectangle.",
        &[],
    ),
    (
        "bind_variable",
        "Let a property follow a variable, or none without `variable`; for colors, use its ID as \
         fill or stroke in update_layers.",
        &[],
    ),
    (
        "bind_variables",
        "bind_variable for several at once.",
        &[("bindings", "{id,property,variable?} as in bind_variable")],
    ),
    (
        "check_design",
        "Find low contrast, cut-off texts, prototype links without a target, and how many colors \
         follow no variable (colors:true lists them).",
        &[],
    ),
    (
        "create_chart",
        "Draw numbers as a line, area or bar chart without axes or labels.",
        &[],
    ),
    ("create_component", "Turn a frame into a component.", &[]),
    (
        "create_components",
        "create_component for several at once.",
        &[("components", "{id,description?}")],
    ),
    (
        "create_instance",
        "Add an instance of a component; `depth` adds the boxes of the layers inside to the answer.",
        &[
            ("props", "as in update_layers"),
            (
                "values",
                "variants and properties: {NAME:text|true|false|component ID}",
            ),
            ("inside", "changes of layers in the component: {id,props}"),
        ],
    ),
    (
        "create_instances",
        "create_instance for several at once.",
        &[(
            "instances",
            "{component,parent?,index?,x?,y?,props?,values?,inside?,depth?} as in create_instance",
        )],
    ),
    (
        "create_layers",
        "Create nested layers, also instances; create_scene is shorter for a whole screen.",
        &[(
            "layers",
            "{kind,props,children?} as in create_scene, but with name, text, x, y, width and \
             height in props, or {kind:\"instance\",component,props?,values?,inside?}",
        )],
    ),
    (
        "create_properties",
        "create_property for several at once.",
        &[("properties", "{layer,kind,name} as in create_property")],
    ),
    (
        "create_property",
        "Let each instance have its own text, icon or hidden layer under a name, for `values`.",
        &[],
    ),
    (
        "create_variants",
        "Make components next to each other the variants of one set, the first one as default.",
        &[("variants", "{id,values:{State:\"On\"}}")],
    ),
    (
        "delete_layers",
        "Delete layers with everything inside them.",
        &[],
    ),
    ("delete_page", "Delete a page with its layers.", &[]),
    (
        "delete_tokens",
        "Delete variables, styles or whole collections (by name); layers keep their look.",
        &[],
    ),
    (
        "describe_tool",
        "Get all details of a tool, if a call fails or its texts here are not enough.",
        &[],
    ),
    (
        "duplicate_layers",
        "Copy layers or a page; x and y are the distance to the original, and IDs inside are the \
         old ones plus `inside_offset`, or listed in `inside`.",
        &[],
    ),
    (
        "export_layer",
        "Export a layer as SVG or CSS (pictures:false leaves out image data).",
        &[],
    ),
    (
        "find_layers",
        "Find layers that match all filters, without reading the tree (page needs another filter).",
        &[],
    ),
    (
        "get_layers",
        "Read a page or layer with 2 levels of children by default; `size` is the measured size \
         where props have no width or height because the layer hugs its content.",
        &[(
            "compact",
            "false adds defaults: x 0, y 0, Inter, weight 400, a name like the text",
        )],
    ),
    (
        "get_screenshot",
        "Draw a layer or page with up to 500,000 pixels; for small texts, use a small `area` \
         [x,y,width,height] or set `scale`.",
        &[],
    ),
    (
        "import_svg",
        "Turn SVG markup into an editable frame of paths (depth:0 for no boxes).",
        &[],
    ),
    (
        "rename_token",
        "Give a variable or a style another name.",
        &[],
    ),
    (
        "set_flow",
        "Make a screen a start of the prototype, or not without `name`.",
        &[],
    ),
    (
        "set_interactions",
        "Replace all prototype interactions of a layer ([] clears them).",
        &[(
            "interactions",
            "{trigger:click|drag|hover|press|mouse_enter|mouse_leave|key|delay,key?:\"Enter\",\
             delay?:ms,actions}, an action is \
             {action:\"navigate\"|\"scroll_to\"|\"swap_overlay\"|\"change_to\",target,transition?}, \
             {action:\"open_overlay\",target,place?:center|top|bottom|left|right|below,dims?,\
             closes_outside?,transition?}, {action:\"back\"|\"close_overlay\"}, \
             {action:\"open_link\",url}, {action:\"set_variable\",variable,to:\"count + 1\"} or \
             {action:\"set_mode\",collection,mode}, and a transition is \
             {kind:instant|dissolve|move|push|slide|smart,from?:left|right|top|bottom,\
             easing?:linear|in|out|in_out|{curve:[x1,y1,x2,y2]}|{spring:0..1},duration?:ms}",
        )],
    ),
    (
        "set_mode",
        "Show a frame, instance or page in another mode of a collection, such as Dark; for a \
         dark screen, use it on a copy.",
        &[],
    ),
    (
        "set_text_styles",
        "Create or change text styles by name; texts use the ID as text_style.",
        &[(
            "styles",
            "{name,font?,font_size?,font_weight?,line_height?,letter_spacing?}",
        )],
    ),
    (
        "set_variables",
        "Create or change variables of one collection by name; without `modes`, a new one has \
         \"Mode 1\".",
        &[(
            "variables",
            "{name,kind:color|number|text|boolean if new,values:{MODE:value|{alias:variable ID}}}",
        )],
    ),
    (
        "set_variant",
        "Change the variant or property values of an instance.",
        &[("values", "{State:\"Hover\",Label:\"Save\"}")],
    ),
    (
        "undo",
        "Undo your last change, and earlier ones if called again.",
        &[],
    ),
    (
        "update_layers",
        "Change properties of layers; others stay, and a mistake stops all unless skip_failed.",
        &[(
            "updates",
            "{id,props} with name, text, width, height and all props of create_scene",
        )],
    ),
    (
        "update_page",
        "Change the name, place or background of a page.",
        &[],
    ),
];
