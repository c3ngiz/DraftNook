//! Components that are versions of the same thing, such as a small and a large button.
//!
//! A frame with the field `component_set` is a set, and the components directly inside are
//! its variants. The name of a variant says which one it is: `Size=Large, Type=Primary`.
//! Nothing else stores it, so name and values never contradict each other.

use crate::{Document, NodeId, Parent};

/// Names of properties with their values, in the order of the name.
pub type Variant = Vec<(String, String)>;

/// `None` if the name does not say it for every part.
pub fn parse_variant(name: &str) -> Option<Variant> {
    let part = |part: &str| {
        let (name, value) = part.split_once('=')?;
        let (name, value) = (name.trim(), value.trim());
        let is_valid = !name.is_empty() && !value.is_empty() && !value.contains('=');
        is_valid.then(|| (name.to_owned(), value.to_owned()))
    };
    name.split(',').map(part).collect()
}

pub fn variant_name(variant: &[(String, String)]) -> String {
    let parts = variant
        .iter()
        .map(|(name, value)| format!("{name}={value}"));
    parts.collect::<Vec<_>>().join(", ")
}

/// A name for the set, and names for its variants. `Button/Large` and `Button/Small` lead
/// to the set `Button` and the values `Large` and `Small`.
pub fn combined_names(names: &[&str]) -> (String, Vec<String>) {
    if names.iter().all(|name| parse_variant(name).is_some()) {
        let names = names.iter().map(|name| (*name).to_owned());
        return ("Component set".to_owned(), names.collect());
    }
    let parts: Vec<Vec<_>> = names
        .iter()
        // These have a meaning in the name of a variant.
        .map(|name| {
            name.split('/')
                .map(|part| part.trim().replace(['=', ','], " "))
                .collect()
        })
        .collect();
    let first = &parts[0];
    let is_common = |index: &usize| {
        parts
            .iter()
            .all(|parts| parts.get(*index) == first.get(*index))
    };
    // At least the last part must remain as a value.
    let shortest = parts.iter().map(Vec::len).min().unwrap_or(1);
    let common = (0..shortest - 1).take_while(is_common).count();
    let set = match common {
        0 => "Component set".to_owned(),
        _ => first[..common].join("/"),
    };
    let count = parts.iter().map(Vec::len).max().unwrap_or(1) - common;
    let variants = parts.iter().map(|parts| {
        let value = |index: usize| match parts.get(common + index) {
            Some(value) if !value.is_empty() => value.clone(),
            _ => "Default".to_owned(),
        };
        let pair = |index| (format!("Property {}", index + 1), value(index));
        variant_name(&(0..count).map(pair).collect::<Vec<_>>())
    });
    (set, variants.collect())
}

impl Document {
    /// The set that this component is a variant of.
    pub fn set_of(&self, component: NodeId) -> Option<NodeId> {
        let node = self.node(component)?;
        let Parent::Node(parent) = node.parent else {
            return None;
        };
        let is_set = self.node(parent)?.component_set.is_some();
        (is_set && node.component.is_some()).then_some(parent)
    }

    /// The layer and those around it that are a variant or show one, from the inside to the
    /// outside, each with its set.
    pub fn sets_around(&self, layer: NodeId) -> Vec<(NodeId, NodeId)> {
        let mut found = vec![];
        let mut next = Some(layer);
        while let Some(id) = next {
            let shown = self.instance(id).map_or(id, |shown| shown.component);
            found.extend(self.set_of(shown).map(|set| (id, set)));
            next = self.node(id).and_then(|node| match node.parent {
                Parent::Node(parent) => Some(parent),
                Parent::Page(_) => None,
            });
        }
        found
    }

    /// The first variant of its set, or the component itself.
    pub fn default_variant(&self, component: NodeId) -> NodeId {
        let variants = self.set_of(component).map(|set| self.variants(set));
        let first = variants.and_then(|variants| Some(variants.first()?.0));
        first.unwrap_or(component)
    }

    /// The name of its set, or its own one.
    pub fn component_name(&self, component: NodeId) -> Option<&str> {
        let named = self.set_of(component).unwrap_or(component);
        Some(&self.node(named)?.name)
    }

    /// Without values if the name of the variant is not usable.
    pub fn variants(&self, set: NodeId) -> Vec<(NodeId, Variant)> {
        let children = self.children(Parent::Node(set)).unwrap_or_default().iter();
        let variants = children.filter_map(|id| {
            let node = self.node(*id).filter(|node| node.component.is_some())?;
            Some((*id, parse_variant(&node.name).unwrap_or_default()))
        });
        variants.collect()
    }

    /// Every property of a set with all of its values.
    pub fn variant_options(&self, set: NodeId) -> Vec<(String, Vec<String>)> {
        let mut options: Vec<(String, Vec<String>)> = vec![];
        for (name, value) in self.variants(set).into_iter().flat_map(|(_, pairs)| pairs) {
            match options.iter_mut().find(|(other, _)| *other == name) {
                Some((_, values)) if values.contains(&value) => {}
                Some((_, values)) => values.push(value),
                None => options.push((name, vec![value])),
            }
        }
        options
    }

    /// Variants that nobody can choose, because another one has the same values or the
    /// name says none.
    pub fn variant_conflicts(&self, set: NodeId) -> Vec<NodeId> {
        let mut variants = self.variants(set);
        // The order in the name does not matter.
        variants.iter_mut().for_each(|(_, pairs)| pairs.sort());
        let is_conflict = |(id, pairs): &&(NodeId, Variant)| {
            let same = variants
                .iter()
                .filter(|(other, other_pairs)| other != id && other_pairs == pairs);
            pairs.is_empty() || same.count() > 0
        };
        variants
            .iter()
            .filter(is_conflict)
            .map(|(id, _)| *id)
            .collect()
    }

    /// The variant for a new value of one property. If the exact combination is missing,
    /// this is the one that has the new value and the most other ones in common.
    pub fn variant_with(&self, component: NodeId, name: &str, value: &str) -> Option<NodeId> {
        let variants = self.variants(self.set_of(component)?);
        let (_, old) = variants.iter().find(|(id, _)| *id == component)?;
        let is_new = |pair: &&(String, String)| pair.0 == name && pair.1 == value;
        let candidates = variants
            .iter()
            .filter(|(_, pairs)| pairs.iter().any(|pair| is_new(&pair)));
        let common = |(_, pairs): &&(NodeId, Variant)| {
            pairs.iter().filter(|pair| old.contains(pair)).count()
        };
        // `max_by_key` would take the last of several equal ones.
        candidates.rev().max_by_key(common).map(|(id, _)| *id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Component, Node, Op, Prop};
    use kurbo::Rect;

    fn set(names: &[&str]) -> (Document, NodeId, Vec<NodeId>) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let mut node = Node::frame(page, "Button", rect);
        node.component_set = Some(Component::default());
        let set = document.add_node(node).unwrap();
        let variants = names.iter().map(|name| {
            let mut node = Node::frame(Parent::Node(set), *name, rect);
            node.component = Some(Component::default());
            document.add_node(node).unwrap()
        });
        let variants = variants.collect();
        (document, set, variants)
    }

    #[test]
    fn names_contain_the_values() {
        let variant = parse_variant("Size=Large,  Type = Primary").unwrap();
        assert_eq!(variant_name(&variant), "Size=Large, Type=Primary");
        for name in [
            "Large",
            "Size=",
            "=Large",
            "Size=Large, ",
            "Size=Large, Primary",
            "",
        ] {
            assert_eq!(parse_variant(name), None, "{name}");
        }
        let names = combined_names(&["Button/Large/Primary", "Button/Small"]);
        let variants = [
            "Property 1=Large, Property 2=Primary",
            "Property 1=Small, Property 2=Default",
        ];
        assert_eq!(
            names,
            ("Button".to_owned(), variants.map(str::to_owned).to_vec())
        );
        let (set, variants) = combined_names(&["Button", "Button"]);
        assert_eq!(set, "Component set");
        assert_eq!(variants, ["Property 1=Button"; 2]);
        let named = ["Size=Large", "Size=Small"];
        assert_eq!(combined_names(&named).1, named);
    }

    #[test]
    fn a_missing_combination_leads_to_the_nearest_one() {
        let (document, set, ids) = set(&[
            "Size=S, Type=A, Icon=No",
            "Size=S, Type=B, Icon=No",
            "Size=L, Type=B, Icon=Yes",
            "Size=L, Type=B, Icon=No",
        ]);
        let options = document.variant_options(set);
        assert_eq!(
            options[0],
            ("Size".to_owned(), vec!["S".to_owned(), "L".to_owned()])
        );
        assert_eq!(document.variant_with(ids[1], "Size", "L"), Some(ids[3]));
        // There is no large one of type A.
        assert_eq!(document.variant_with(ids[0], "Size", "L"), Some(ids[3]));
        assert_eq!(document.variant_with(ids[2], "Type", "A"), Some(ids[0]));
        assert_eq!(document.variant_with(ids[2], "Size", "XL"), None);
    }

    #[test]
    fn conflicts_are_shown_and_can_be_repaired() {
        let (mut document, set, ids) = set(&["A=1, B=2", "B=2, A=1", "A=2, B=2", "Something"]);
        assert_eq!(document.variant_conflicts(set), [ids[0], ids[1], ids[3]]);
        let op = Op::Set {
            node: ids[1],
            prop: Prop::Name("A=3, B=2".to_owned()),
        };
        document.apply(op).unwrap();
        assert_eq!(document.variant_conflicts(set), [ids[3]]);
        assert_eq!(document.component_name(ids[0]), Some("Button"));

        // Outside of the set, it is an ordinary component.
        let op = Op::Move {
            node: ids[0],
            parent: Parent::Page(document.pages()[0].id),
            index: 0,
        };
        document.apply(op).unwrap();
        assert_eq!(document.set_of(ids[0]), None);
        assert_eq!(document.component_name(ids[0]), Some("A=1, B=2"));
        assert_eq!(document.variants(set).len(), 3);
    }
}
