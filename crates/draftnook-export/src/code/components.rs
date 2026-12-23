//! Finds out which parts of a layer can be written as calls of components, and what has to be
//! passed to them.

use draftnook_doc::{Document, NodeId, PropertyKind};

use super::css;
use super::model::{Content, Element, Model};
use super::{camel, pascal, unique};

pub(crate) struct Component<'a> {
    /// `None` for the layer that was selected.
    pub id: Option<NodeId>,
    pub name: String,
    pub element: &'a Element,
    pub params: Vec<Param>,
}

/// Something that differs between the instances.
pub(crate) struct Param {
    /// Leads to the element: the index of a child, then of a child in it, and so on.
    pub path: Vec<usize>,
    pub name: String,
    /// The value in the component itself.
    pub default: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Text(String),
    /// An index in `Model::pictures`.
    Picture(usize),
    Hidden(bool),
}

/// The selected layer comes first.
pub(crate) fn components<'a>(model: &'a Model, document: &Document) -> Vec<Component<'a>> {
    let mut names = vec![];
    let mut found = Finder {
        model,
        document,
        components: vec![],
    };
    found.components.push(Component {
        id: None,
        name: unique(pascal(&model.root.node.name), &mut names),
        element: &model.root,
        params: vec![],
    });
    let mut next = 0;
    while let Some(component) = found.components.get(next) {
        let element = component.element;
        found.add_properties(next, element, &mut vec![]);
        found.visit(element, &mut names, true);
        next += 1;
    }
    found.components
}

struct Finder<'a, 'b> {
    model: &'a Model,
    document: &'b Document,
    components: Vec<Component<'a>>,
}

impl<'a> Finder<'a, '_> {
    /// Adds the components that are used in here, and what is passed to them.
    fn visit(&mut self, element: &'a Element, names: &mut Vec<String>, is_root: bool) {
        let call = (!is_root)
            .then(|| differences(self.model, element))
            .flatten();
        let (Some(id), Some(differences)) = (element.component, call) else {
            for child in element.children() {
                self.visit(child, names, false);
            }
            return;
        };
        let known = self
            .components
            .iter()
            .position(|component| component.id == Some(id));
        let index = known.unwrap_or_else(|| {
            let mut name = self
                .document
                .component_name(id)
                .unwrap_or_default()
                .to_owned();
            if self.document.set_of(id).is_some()
                && let Some(node) = self.document.node(id)
            {
                // A variant has a name like "Size=Large".
                let values = node.name.split(',').filter_map(|part| part.split_once('='));
                values.for_each(|(_, value)| name = format!("{name} {value}"));
            }
            self.components.push(Component {
                id: Some(id),
                name: unique(pascal(&name), names),
                element: &self.model.definitions[&id],
                params: vec![],
            });
            self.components.len() - 1
        });
        for (path, value) in differences {
            self.add_param(index, path, &value);
        }
    }

    /// Properties of the component are always passed, even if no instance changes them.
    fn add_properties(&mut self, index: usize, element: &Element, path: &mut Vec<usize>) {
        if element.hidden {
            return;
        }
        let links = &element.node.links;
        let values = [
            (PropertyKind::Visible, Some(Value::Hidden(false))),
            (PropertyKind::Text, element.value()),
            (PropertyKind::Component, element.value()),
        ];
        for (kind, value) in values {
            if let Some(value) = value.filter(|value| value.kind() == kind)
                && links.contains_key(&kind)
            {
                self.add_param(index, path.clone(), &value);
            }
        }
        // The layers in an instance belong to the component of that.
        if element.component.is_none() || path.is_empty() {
            for (child, element) in element.all_children().iter().enumerate() {
                path.push(child);
                self.add_properties(index, element, path);
                path.pop();
            }
        }
    }

    /// `value` is one that the element has in an instance.
    fn add_param(&mut self, index: usize, path: Vec<usize>, value: &Value) {
        let component = &self.components[index];
        let kind = value.kind();
        let mut params = component.params.iter();
        if params.any(|param| param.path == path && param.default.kind() == kind) {
            return;
        }
        let Some(target) = component.element.at(&path) else {
            return;
        };
        let property = |kind| {
            let id = target.node.links.get(&kind)?;
            let all = component
                .id
                .map_or(&[][..], |id| self.document.properties(id));
            all.iter().find(|property| property.id == *id)
        };
        let default = match (value, target.value()) {
            (Value::Text(_) | Value::Picture(_), Some(default)) => default,
            _ => Value::Hidden(target.hidden),
        };
        let name = match property(kind) {
            Some(property) => property.name.clone(),
            None if kind == PropertyKind::Visible => format!("show {}", target.node.name),
            None => target.node.name.clone(),
        };
        let mut names: Vec<_> = component
            .params
            .iter()
            .map(|param| param.name.clone())
            .collect();
        names.push("className".to_owned());
        let name = unique(camel(&name), &mut names);
        // An instance on the way has to pass it on.
        let element = component.element;
        let inner = (1..path.len()).find_map(|length| {
            let id = element.at(&path[..length])?.component?;
            let inner = self
                .components
                .iter()
                .position(|other| other.id == Some(id))?;
            Some((inner, path[length..].to_vec()))
        });
        self.components[index].params.push(Param {
            path,
            name,
            default,
        });
        if let Some((inner, path)) = inner {
            self.add_param(inner, path, value);
        }
    }
}

impl Value {
    pub fn kind(&self) -> PropertyKind {
        match self {
            Self::Text(_) => PropertyKind::Text,
            Self::Picture(_) => PropertyKind::Component,
            Self::Hidden(_) => PropertyKind::Visible,
        }
    }
}

impl Element {
    /// `None` for a box, which a component can only show or hide.
    fn value(&self) -> Option<Value> {
        match &self.content {
            Content::Text(content) => Some(Value::Text(content.text.clone())),
            Content::Picture(index, _) => Some(Value::Picture(*index)),
            Content::Children(_) => None,
        }
    }
}

/// What an instance has to pass to its component. `None` if it differs in other ways, so it
/// has to be written out. A picture alone needs no component.
pub(crate) fn differences(model: &Model, instance: &Element) -> Option<Vec<(Vec<usize>, Value)>> {
    let definition = model.definitions.get(&instance.component?)?;
    if matches!(definition.content, Content::Picture(..)) {
        return None;
    }
    let mut found = vec![];
    compare(model, definition, instance, &mut vec![], &mut found).then_some(found)
}

fn compare(
    model: &Model,
    a: &Element,
    b: &Element,
    path: &mut Vec<usize>,
    found: &mut Vec<(Vec<usize>, Value)>,
) -> bool {
    match (&a.content, &b.content) {
        _ if a.hidden && b.hidden => return true,
        // What it would look like is unknown.
        _ if a.hidden => return false,
        _ if b.hidden => {
            found.push((path.clone(), Value::Hidden(true)));
            return true;
        }
        (Content::Text(a), Content::Text(b)) if a.text != b.text => {
            found.push((path.clone(), Value::Text(b.text.clone())));
        }
        (Content::Picture(a, _), Content::Picture(b, _)) if a != b => {
            found.push((path.clone(), Value::Picture(*b)));
        }
        (Content::Text(_), Content::Text(_)) | (Content::Picture(..), Content::Picture(..)) => {}
        (Content::Children(first), Content::Children(second)) if first.len() == second.len() => {
            let is_same = path.is_empty() || a.component == b.component;
            let same_children = |(index, (one, two)): (usize, (&Element, &Element))| {
                path.push(index);
                let place = |element, parent| css::place(model, element, Some(parent));
                let is_same = (two.hidden || place(one, a) == place(two, b))
                    && compare(model, one, two, path, found);
                path.pop();
                is_same
            };
            if !is_same || !first.iter().zip(second).enumerate().all(same_children) {
                return false;
            }
        }
        _ => return false,
    }
    css::look(model, a) == css::look(model, b)
}
