//! What follows from a change: a longer text, for example, needs a larger layer.

use std::collections::BTreeSet;

use draftnook_doc::{Document, Node, Op, OpError, Parent, Prop, Sizing};

use crate::Editor;
use crate::components::libraries::with_shared;
use crate::layout::auto_layout::keep_places;
use crate::layout::group::remove_empty;
use crate::text::fit;

impl Editor {
    /// The document after these operations, and the operations with everything added that
    /// follows from them: a longer text, for example, needs a larger layer.
    pub(crate) fn settle(&self, new: Vec<Op>) -> Result<(Document, Vec<Op>), OpError> {
        self.settle_with(new, false)
    }

    pub(crate) fn settle_with(
        &self,
        new: Vec<Op>,
        ignore_constraints: bool,
    ) -> Result<(Document, Vec<Op>), OpError> {
        self.check_shared(&new)?;
        self.settle_after_with(self.copies_for(&new), new, ignore_constraints)
    }

    /// `copies` belong to libraries and come first. Nothing else may change copied items.
    pub(crate) fn settle_after(
        &self,
        copies: Vec<Op>,
        new: Vec<Op>,
    ) -> Result<(Document, Vec<Op>), OpError> {
        self.settle_after_with(copies, new, false)
    }

    fn settle_after_with(
        &self,
        copies: Vec<Op>,
        new: Vec<Op>,
        ignore_constraints: bool,
    ) -> Result<(Document, Vec<Op>), OpError> {
        let mut wanted = keep_places(&self.document, &new);
        if !ignore_constraints {
            wanted.extend(self.follow_frames(&new));
        }
        wanted.extend(new);
        let mut ops = vec![];
        let mut document = self.source.clone();
        for op in copies {
            document.apply(op.clone())?;
            ops.push(op);
        }
        let mut touched = BTreeSet::new();
        let mut resized = BTreeSet::new();
        let mut parents = BTreeSet::new();
        // Looking for this again for each of thousands of deleted layers would take seconds.
        let mut used = None;
        let wanted = wanted.into_iter().flat_map(|op| self.without_bindings(op));
        for op in wanted {
            let op = with_shared(&document, op);
            let steps = match op {
                Op::Remove { node } if !self.document.is_inside_instance(node) => {
                    let used = used.get_or_insert_with(|| document.used_components());
                    let mut dropped = document.with_descendants(node).into_iter();
                    match dropped.any(|id| used.contains(&id)) {
                        true => self.to_source(&document, op),
                        false => vec![op],
                    }
                }
                op => self.to_source(&document, op),
            };
            // A removal only takes instances away, but other steps can add some.
            if steps.iter().any(|op| !matches!(op, Op::Remove { .. })) {
                used = None;
            }
            ops.extend(steps.iter().cloned());
            for op in &steps {
                if let Op::Remove { node } | Op::Move { node, .. } = op
                    && let Some(Parent::Node(parent)) = document.node(*node).map(|node| node.parent)
                {
                    parents.insert(parent);
                }
                document.apply(op.clone())?;
                match op {
                    Op::Set { node, prop } => match prop {
                        Prop::Size(_) => {
                            touched.insert(*node);
                            resized.insert(*node);
                        }
                        Prop::Kind(_) | Prop::Text(_) => _ = touched.insert(*node),
                        _ => {}
                    },
                    Op::Insert { subtree, .. } => touched.extend(subtree.ids()),
                    _ => {}
                }
            }
        }
        for id in touched {
            let Some(node) = document.node(id) else {
                continue;
            };
            let old = self.document.node(id).filter(|_| resized.contains(&id));
            let mut props = fit(&self.fonts, old, node);
            props.extend(old.and_then(|old| fixed(old, node)));
            for prop in props {
                let op = Op::Set { node: id, prop };
                document.apply(op.clone())?;
                ops.push(op);
            }
        }
        self.release_connectors(&mut document, &mut ops)?;
        self.fit_bound_texts(&mut document, &mut ops)?;
        remove_empty(&mut document, parents, &mut ops)?;
        ops.extend(document.tidy_slides()?);
        Ok((document, ops))
    }
}

/// A layer that someone gave another size no longer follows its content or its frame in
/// this direction.
fn fixed(old: &Node, node: &Node) -> Option<Prop> {
    let [mut horizontal, mut vertical] = node.sizing;
    if old.size.width != node.size.width {
        horizontal = Sizing::Fixed;
    }
    if old.size.height != node.size.height {
        vertical = Sizing::Fixed;
    }
    let sizing = [horizontal, vertical];
    (sizing != node.sizing).then_some(Prop::Sizing(sizing))
}
