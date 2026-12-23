//! What a layer is, independent of any language.

use std::collections::BTreeMap;

use draftnook_doc::kurbo::Rect;
use draftnook_doc::{
    BindTarget, Color, Document, Effect, EffectKind, Fill, Node, NodeId, NodeKind, Paint, Parent,
    Sizing, Stroke, TextContent, Transform, VariableId, VariableValue, sizing_of,
};
use draftnook_text::Fonts;

use super::{kebab, number};
use crate::names::FileNames;

pub(crate) struct Model {
    pub root: Element,
    /// The components of all instances. Languages without components do not need them.
    pub definitions: BTreeMap<NodeId, Element>,
    /// See `Code::pictures`.
    pub pictures: Vec<(String, NodeId)>,
    /// The name of every variable that is used, and its value around the root.
    pub variables: BTreeMap<VariableId, (String, VariableValue)>,
}

pub(crate) struct Element {
    pub id: NodeId,
    /// With a position in the box of the parent, also in a group.
    pub node: Node,
    /// Whether the parent arranges it.
    pub in_flow: bool,
    /// Then there is no content.
    pub hidden: bool,
    /// If this is an instance.
    pub component: Option<NodeId>,
    pub sizing: [Sizing; 2],
    pub content: Content,
    /// Variables that have another value from here on, because a mode was chosen.
    pub variables: BTreeMap<VariableId, VariableValue>,
    /// What the code cannot say.
    pub notes: Vec<&'static str>,
}

pub(crate) enum Content {
    Children(Vec<Element>),
    Text(TextContent),
    /// The index of the picture, and its place from the top left corner of the layer. A
    /// shadow, for example, can make it larger than the layer.
    Picture(usize, Rect),
}

/// A number, and the name of the variable that it comes from.
pub(crate) struct Number<'a> {
    pub value: f64,
    pub variable: Option<&'a str>,
}

impl Model {
    pub fn new(document: &Document, id: NodeId, fonts: &Fonts) -> Option<Self> {
        let mut builder = Builder {
            document,
            fonts,
            names: FileNames::default(),
            pictures: vec![],
            contents: vec![],
        };
        let mut root = builder.element(id, None).filter(|root| !root.hidden)?;
        let mut definitions = BTreeMap::new();
        let mut open = components_in(&root);
        while let Some(id) = open.pop() {
            if !definitions.contains_key(&id)
                && let Some(element) = builder.element(id, None)
            {
                open.extend(components_in(&element));
                definitions.insert(id, element);
            }
        }
        let mut used = vec![];
        collect_variables(&root, &mut used);
        let modes = document.modes_at(id);
        let mut variables = BTreeMap::new();
        for id in used {
            let value = document.variable_value(id, &modes);
            // What a text says is not a part of its style.
            if let Some(value @ (VariableValue::Color(_) | VariableValue::Number(_))) = value {
                variables.insert(id, (variable_name(document, id), value.clone()));
            }
        }
        let values = variables.iter().map(|(id, (_, value))| (*id, value));
        change_variables(document, &mut root.content, &values.collect());
        Some(Self {
            root,
            definitions,
            pictures: builder.pictures,
            variables,
        })
    }

    pub fn variable(&self, id: VariableId) -> Option<&str> {
        self.variables.get(&id).map(|(name, _)| name.as_str())
    }

    /// `None` if the layer does not have this property.
    pub fn number(&self, node: &Node, target: BindTarget) -> Option<Number<'_>> {
        let VariableValue::Number(value) = target.value(node)? else {
            return None;
        };
        let variable = node.bindings.get(&target);
        Some(Number {
            value,
            variable: variable.and_then(|id| self.variable(*id)),
        })
    }
}

struct Builder<'a> {
    document: &'a Document,
    fonts: &'a Fonts,
    names: FileNames,
    pictures: Vec<(String, NodeId)>,
    /// Of the pictures, so that equal icons share a file.
    contents: Vec<Vec<u8>>,
}

impl Builder<'_> {
    fn element(&mut self, id: NodeId, parent: Option<&Node>) -> Option<Element> {
        let own = self.document.node(id)?;
        let mut node = self.document.measured(id)?.into_owned();
        let place = self.document.to_page(own.parent).inverse();
        let bounds = |node: &Node| {
            let place = node.transform.to_affine(node.size);
            place.transform_rect_bbox(node.size.to_rect())
        };
        let picture = self
            .picture(id, &node)
            .filter(|_| own.visible)
            .map(|(index, area)| {
                // From the page to the coordinates of the parent, and then to the layer.
                // shortcut: a parent that is turned itself turns the picture twice, change it when
                // the export can ignore the layers around.
                let area = place.transform_rect_bbox(area) - bounds(&node).origin().to_vec2();
                Content::Picture(index, area)
            });
        if let Some(parent) = parent.filter(|parent| parent.kind.is_group()) {
            // The box of a group starts somewhere else than its coordinates.
            let Parent::Node(group) = own.parent else {
                return None;
            };
            let place = self
                .document
                .node(group)?
                .transform
                .to_affine(Default::default())
                * node.transform.to_affine(node.size);
            let place = parent.transform.to_affine(parent.size).inverse() * place;
            node.transform = node.transform.with_affine(place, node.size);
        }
        if picture.is_some() {
            // The picture is turned already.
            let bounds = bounds(&node);
            node.transform = Transform::at(bounds.origin());
            node.size = bounds.size();
        }
        let in_flow = !node.absolute && parent.is_some_and(|node| node.auto_layout().is_some());
        let mut sizing = sizing_of(&node);
        if node.kind.is_group() {
            sizing = [Sizing::Fixed; 2];
        }
        let mut notes = vec![];
        let content = match picture {
            Some(picture) => picture,
            None if !own.visible => Content::Children(vec![]),
            None => {
                notes = missing(&node);
                match &node.kind {
                    NodeKind::Text(content) => Content::Text(content.clone()),
                    _ => {
                        let ids = node.children.clone();
                        let children = ids
                            .into_iter()
                            .filter_map(|id| self.element(id, Some(&node)));
                        Content::Children(children.collect())
                    }
                }
            }
        };
        Some(Element {
            id,
            node,
            in_flow,
            hidden: !own.visible,
            component: self
                .document
                .instance(id)
                .map(|instance| instance.component),
            sizing,
            content,
            variables: BTreeMap::new(),
            notes,
        })
    }

    /// The index of the picture and its place on the page. `None` for what boxes and texts
    /// can show.
    fn picture(&mut self, id: NodeId, node: &Node) -> Option<(usize, Rect)> {
        if !is_picture(self.document, node) {
            return None;
        }
        let scene = draftnook_scene::build_layers(self.document, &[id], self.fonts);
        let bounds = scene.bounds()?;
        let bytes = crate::svg(&scene, 1.0, false).ok()?.bytes;
        let known = self.contents.iter().position(|other| *other == bytes);
        let index = known.unwrap_or_else(|| {
            let name = self.names.add(&kebab(&node.name), "", "svg");
            self.pictures.push((name.replace(' ', "-"), id));
            self.contents.push(bytes);
            self.contents.len() - 1
        });
        Some((index, bounds))
    }
}

/// Shapes, and frames with nothing else inside, which are usually icons.
fn is_picture(document: &Document, node: &Node) -> bool {
    let has_image = node.paints().any(|fill| {
        fill.visible && matches!(fill.paint, Paint::Image { .. } | Paint::Pattern { .. })
    });
    match &node.kind {
        NodeKind::Path(_)
        | NodeKind::Polygon { .. }
        | NodeKind::Star { .. }
        | NodeKind::Line { .. }
        | NodeKind::Boolean { .. } => true,
        kind @ NodeKind::Ellipse { .. } => has_image || *kind != NodeKind::FULL_ELLIPSE,
        NodeKind::Rectangle => has_image,
        NodeKind::Text(_) => false,
        NodeKind::Board(_) => true,
        NodeKind::Frame { .. } | NodeKind::Group | NodeKind::Section | NodeKind::Instance(_) => {
            let children = node.children.iter().filter_map(|id| document.node(*id));
            let mut children = children.filter(|child| child.visible).peekable();
            let is_plain = node.auto_layout().is_none() && node.paints().next().is_none();
            children.peek().is_some()
                && (children.clone().any(|child| child.mask.is_some())
                    || (is_plain && children.all(|child| is_picture(document, child))))
        }
    }
}

/// What gets lost in every language.
fn missing(node: &Node) -> Vec<&'static str> {
    let mut notes = vec![];
    if node
        .paints()
        .any(|fill| fill.visible && fill.color().is_none() && fill.gradient().is_none())
    {
        notes.push("the picture in the background is missing");
    }
    for effect in node.effects.iter().filter(|effect| effect.visible) {
        match effect.kind {
            EffectKind::Noise(_) => notes.push("the noise is missing"),
            EffectKind::Texture(_) => notes.push("the texture is missing"),
            EffectKind::Glass(_) => notes.push("the glass is only blurry"),
            EffectKind::LayerBlur(blur) | EffectKind::BackgroundBlur(blur) => {
                if blur.progress.is_some() {
                    notes.push("the blur is the same everywhere");
                }
            }
            EffectKind::DropShadow(_) | EffectKind::InnerShadow(_) => {}
        }
    }
    if node
        .strokes
        .iter()
        .filter(|stroke| stroke.fill.visible)
        .count()
        > 1
    {
        notes.push("there is only one of the strokes");
    }
    if node
        .strokes
        .iter()
        .any(|stroke| stroke.fill.visible && stroke.fill.color().is_none())
    {
        notes.push("the stroke is missing, because it has no single color");
    }
    notes
}

impl Element {
    /// Those that can be seen.
    pub fn children(&self) -> impl Iterator<Item = &Self> {
        self.all_children().iter().filter(|child| !child.hidden)
    }

    /// Every step of the path is the index of a child.
    pub fn at(&self, path: &[usize]) -> Option<&Self> {
        let mut steps = path.iter();
        steps.try_fold(self, |element, index| element.all_children().get(*index))
    }

    pub fn all_children(&self) -> &[Self] {
        match &self.content {
            Content::Children(children) => children,
            Content::Text(_) | Content::Picture(..) => &[],
        }
    }

    pub fn fills(&self) -> impl DoubleEndedIterator<Item = &Fill> {
        self.node
            .fills
            .iter()
            .filter(|fill| fill.visible && (fill.color().is_some() || fill.gradient().is_some()))
    }

    pub fn effects(&self) -> impl Iterator<Item = &Effect> {
        self.node.effects.iter().filter(|effect| effect.visible)
    }

    /// The color of its stroke with the width, the same on all sides or not.
    pub fn stroke(&self) -> Option<(&Stroke, Color)> {
        let mut strokes = self.node.strokes.iter().rev();
        strokes.find_map(|stroke| {
            let color = stroke.fill.color().filter(|_| stroke.fill.visible)?;
            Some((stroke, color))
        })
    }
}

fn components_in(element: &Element) -> Vec<NodeId> {
    let inside = element.children().flat_map(components_in);
    element.component.into_iter().chain(inside).collect()
}

fn own_variables(node: &Node) -> impl Iterator<Item = VariableId> {
    // The clone gives access to all colors in one place.
    let colors: Vec<_> = node
        .clone()
        .colors_mut()
        .filter_map(|color| color.variable)
        .collect();
    colors.into_iter().chain(node.bindings.values().copied())
}

fn collect_variables(element: &Element, used: &mut Vec<VariableId>) {
    if !matches!(element.content, Content::Picture(..)) {
        used.extend(own_variables(&element.node));
    }
    for child in element.children() {
        collect_variables(child, used);
    }
}

fn change_variables(
    document: &Document,
    content: &mut Content,
    around: &BTreeMap<VariableId, &VariableValue>,
) {
    let Content::Children(children) = content else {
        return;
    };
    for child in children {
        let mut inside = around.clone();
        if !child.node.modes.is_empty() {
            let modes = document.modes_at(child.id);
            let mut used = vec![];
            collect_variables(child, &mut used);
            for id in used {
                if let Some(value) = document.variable_value(id, &modes)
                    && around.get(&id).is_some_and(|other| *other != value)
                {
                    child.variables.insert(id, value.clone());
                    inside.insert(id, value);
                }
            }
        }
        change_variables(document, &mut child.content, &inside);
    }
}

/// Its name, with that of its collection if there is another one with the same name.
fn variable_name(document: &Document, id: VariableId) -> String {
    let collections = document.collections().iter();
    let all = collections.flat_map(|collection| {
        let variables = collection.variables.iter();
        variables.map(move |variable| (collection, variable))
    });
    let Some((collection, variable)) = all.clone().find(|(_, variable)| variable.id == id) else {
        return String::new();
    };
    let name = kebab(&variable.name);
    match all.filter(|(_, other)| kebab(&other.name) == name).count() {
        1 => name,
        _ => kebab(&format!("{} {}", collection.name, variable.name)),
    }
}

/// The hexadecimal digits of a color, with its opacity if it has one.
pub(crate) fn hex(color: Color) -> String {
    let [red, green, blue, alpha] = color.to_bytes();
    match alpha {
        255 => format!("#{red:02X}{green:02X}{blue:02X}"),
        _ => format!("#{red:02X}{green:02X}{blue:02X}{alpha:02X}"),
    }
}

/// The value of a variable in the way of CSS.
pub(crate) fn value_text(value: &VariableValue) -> String {
    match value {
        VariableValue::Color(color) => hex(*color),
        VariableValue::Number(value) => format!("{}px", number(*value)),
        VariableValue::Text(_) | VariableValue::Boolean(_) | VariableValue::Alias(_) => {
            String::new()
        }
    }
}
