//! Turning frames into auto layouts and back, and how layers get their size.
//!
//! The arranging itself happens in `draftnook_scene::laid_out`.

use draftnook_doc::kurbo::Rect;
use draftnook_doc::{
    Align, Alignment, AutoLayout, Direction, Document, Gap, Node, NodeId, NodeKind, Op, Parent,
    Prop, Sizing, TextContent, TextSizing,
};

use crate::Editor;

/// Layers that differ less than this still count as aligned.
const TOLERANCE: f64 = 1.5;
/// For a single layer, which shows no gap yet.
const DEFAULT_GAP: f64 = 8.0;

impl Editor {
    /// Frames start to arrange their content. Everything else gets a new frame around it.
    pub(crate) fn add_auto_layout(&mut self) {
        let is_plain = |id: &NodeId| {
            let node = self.document.node(*id);
            let is_plain =
                |node: &Node| matches!(node.kind, NodeKind::Frame { .. }) && node.layout.is_none();
            node.is_some_and(is_plain) && self.document.instance(*id).is_none()
        };
        let is_wrapped = !self.selection.iter().all(is_plain);
        if is_wrapped {
            self.wrap_selection(NodeKind::Frame { clip: false });
        }
        let ops = self.selection.iter().flat_map(|id| self.arranged(*id));
        // The new frame and its layout are one step.
        self.change(ops.collect(), is_wrapped);
    }

    pub(crate) fn has_auto_layout(&self) -> bool {
        self.selected_nodes()
            .any(|node| node.auto_layout().is_some())
    }

    /// Everything stays where the layout has put it.
    pub(crate) fn remove_auto_layout(&mut self) {
        let mut ops = vec![];
        for id in &self.selection {
            let node = self.document.node(*id);
            let Some(node) = node.filter(|node| node.auto_layout().is_some()) else {
                continue;
            };
            let set = |prop| Op::Set { node: *id, prop };
            let sizing = node.sizing.map(|sizing| match sizing {
                Sizing::Hug => Sizing::Fixed,
                sizing => sizing,
            });
            ops.push(set(Prop::Layout(None)));
            ops.push(set(Prop::Size(node.size)));
            ops.push(set(Prop::Sizing(sizing)));
        }
        self.commit(ops);
    }

    /// The operations that turn a frame into an auto layout that looks nearly the same.
    fn arranged(&self, id: NodeId) -> Vec<Op> {
        let Some(frame) = self.document.node(id) else {
            return vec![];
        };
        let mut children: Vec<_> = frame
            .children
            .iter()
            .filter_map(|id| {
                let node = self.document.measured(*id).filter(|node| !node.absolute)?;
                let affine = node.transform.to_affine(node.size);
                Some((*id, affine.transform_rect_bbox(node.size.to_rect())))
            })
            .collect();
        let rects: Vec<_> = children.iter().map(|(_, rect)| *rect).collect();
        let (layout, sizing) = guess(&rects, frame);
        // The first one is on the left or at the top.
        children.sort_by(|(_, a), (_, b)| match layout.direction {
            Direction::Row => a.x0.total_cmp(&b.x0),
            Direction::Column => a.y0.total_cmp(&b.y0),
        });
        let mut ops: Vec<_> = children
            .iter()
            .enumerate()
            .map(|(index, (node, _))| Op::Move {
                node: *node,
                parent: Parent::Node(id),
                index,
            })
            .collect();
        let props = [Prop::Layout(Some(layout)), Prop::Sizing(sizing)];
        ops.extend(props.map(|prop| Op::Set { node: id, prop }));
        ops
    }

    /// Which sizings make sense for all selected layers in one direction, 0 for the width
    /// and 1 for the height.
    pub fn sizings(&self, axis: usize) -> Vec<Sizing> {
        let nodes: Vec<_> = self.selected_nodes().collect();
        let mut sizings = vec![Sizing::Fixed];
        let is_text = |node: &Node| matches!(node.kind, NodeKind::Text(_));
        if nodes
            .iter()
            .all(|node| node.auto_layout().is_some() || is_text(node))
        {
            sizings.push(Sizing::Hug);
        }
        let can_fill = |node: &Node| match node.kind {
            NodeKind::Group | NodeKind::Boolean { .. } => false,
            _ if !node.transform.is_upright() => false,
            NodeKind::Line { .. } => axis == 0,
            _ => true,
        };
        if nodes
            .iter()
            .all(|node| can_fill(node) && self.document.layout_around(node).is_some())
        {
            sizings.push(Sizing::Fill);
        }
        sizings
    }

    /// The operations that give the selected layers another sizing. They keep their
    /// current size where the new one is fixed.
    pub fn set_sizing(&self, axis: usize, new: Sizing) -> Vec<Op> {
        let mut ops = vec![];
        let mut parents = vec![];
        for id in &self.selection {
            let Some(node) = self.document.node(*id) else {
                continue;
            };
            let set = |prop| Op::Set { node: *id, prop };
            let mut sizing = node.sizing;
            sizing[axis] = new;
            if let NodeKind::Text(content) = &node.kind {
                let content = text_with(content, axis, new);
                ops.push(set(Prop::Kind(NodeKind::Text(content))));
                if new == Sizing::Hug {
                    sizing[axis] = Sizing::Fixed;
                }
            }
            ops.push(set(Prop::Size(node.size)));
            ops.push(set(Prop::Sizing(sizing)));
            if let Parent::Node(parent) = node.parent
                && new == Sizing::Fill
                && !parents.contains(&parent)
            {
                parents.push(parent);
            }
        }
        for parent in parents {
            ops.extend(self.stop_hugging(parent, axis));
        }
        ops
    }

    /// A frame cannot hug layers that all want to fill it.
    fn stop_hugging(&self, id: NodeId, axis: usize) -> Vec<Op> {
        let Some(frame) = self.document.node(id) else {
            return vec![];
        };
        let fills = |id: &NodeId| {
            let node = self.document.node(*id);
            let is_arranged = |node: &Node| node.visible && !node.absolute;
            self.selection.contains(id)
                || node.is_some_and(|node| !is_arranged(node) || node.sizing[axis] == Sizing::Fill)
        };
        if frame.sizing[axis] != Sizing::Hug || !frame.children.iter().all(fills) {
            return vec![];
        }
        let mut sizing = frame.sizing;
        sizing[axis] = Sizing::Fixed;
        let props = [Prop::Size(frame.size), Prop::Sizing(sizing)];
        props.map(|prop| Op::Set { node: id, prop }).into()
    }
}

/// How a layer gets its size in both directions, in the words of auto layout.
pub fn sizing_of(node: &Node) -> [Sizing; 2] {
    let NodeKind::Text(content) = &node.kind else {
        return node.sizing;
    };
    let own = match content.sizing {
        TextSizing::AutoWidth => [Sizing::Hug, Sizing::Hug],
        TextSizing::AutoHeight => [Sizing::Fixed, Sizing::Hug],
        TextSizing::Fixed => [Sizing::Fixed, Sizing::Fixed],
    };
    [0, 1].map(|axis| match node.sizing[axis] {
        Sizing::Fill => Sizing::Fill,
        _ => own[axis],
    })
}

/// A text has one setting for both directions.
fn text_with(content: &TextContent, axis: usize, new: Sizing) -> TextContent {
    let sizing = match (axis, new) {
        (0, Sizing::Hug) => TextSizing::AutoWidth,
        (0, _) if content.sizing == TextSizing::AutoWidth => TextSizing::AutoHeight,
        (1, Sizing::Hug) if content.sizing == TextSizing::Fixed => TextSizing::AutoHeight,
        (1, Sizing::Fixed | Sizing::Fill) => TextSizing::Fixed,
        _ => content.sizing,
    };
    TextContent {
        sizing,
        ..content.clone()
    }
}

/// What the operations forget: the calculated place of a layer that leaves its auto
/// layout. Without this, it would jump to where it was before it came in.
pub(crate) fn keep_places(document: &Document, ops: &[Op]) -> Vec<Op> {
    let layout_of = |parent| match parent {
        Parent::Node(id) => document.node(id).and_then(Node::auto_layout),
        Parent::Page(_) => None,
    };
    let mut kept = vec![];
    for op in ops {
        let (leaving, stays_inside) = match op {
            Op::Move { node, parent, .. } => {
                let old = document.node(*node).map(|node| node.parent);
                let leaves = old != Some(*parent)
                    && document
                        .node(*node)
                        .is_some_and(|node| document.layout_around(node).is_some());
                let leaving = if leaves { vec![*node] } else { vec![] };
                (leaving, layout_of(*parent).is_some())
            }
            Op::Set {
                node,
                prop: Prop::Layout(None),
            } => {
                let node = document.node(*node);
                let node = node.filter(|node| node.auto_layout().is_some());
                let children = node.map_or(vec![], |node| node.children.clone());
                let is_arranged =
                    |id: &NodeId| document.node(*id).is_some_and(|node| !node.absolute);
                (children.into_iter().filter(is_arranged).collect(), false)
            }
            Op::Set {
                node,
                prop: Prop::Transform(new),
            } => {
                // A turned layer cannot fill its frame, so it keeps the size it has.
                if let Some(old) = document.node(*node)
                    && old.transform.is_upright()
                    && !new.is_upright()
                    && old.sizing.contains(&Sizing::Fill)
                {
                    let props = [Prop::Size(old.size), Prop::Sizing(without_fill(old))];
                    kept.extend(props.map(|prop| Op::Set { node: *node, prop }));
                }
                continue;
            }
            Op::Set {
                node,
                prop: Prop::Absolute(true),
            } => {
                let old = document.node(*node);
                let leaves = old.is_some_and(|old| document.layout_around(old).is_some());
                (if leaves { vec![*node] } else { vec![] }, false)
            }
            _ => continue,
        };
        for id in leaving {
            let Some(node) = document.node(id) else {
                continue;
            };
            let props = [Prop::Transform(node.transform), Prop::Size(node.size)];
            kept.extend(props.map(|prop| Op::Set { node: id, prop }));
            if !stays_inside && node.sizing.contains(&Sizing::Fill) {
                let prop = Prop::Sizing(without_fill(node));
                kept.push(Op::Set { node: id, prop });
            }
        }
    }
    kept
}

fn without_fill(node: &Node) -> [Sizing; 2] {
    node.sizing.map(|sizing| match sizing {
        Sizing::Fill => Sizing::Fixed,
        sizing => sizing,
    })
}

/// Finds the settings that change the picture the least.
fn guess(children: &[Rect], frame: &Node) -> (AutoLayout, [Sizing; 2]) {
    let mut layout = AutoLayout::new(Direction::Row);
    layout.gap = Gap::Fixed(DEFAULT_GAP);
    let Some(area) = children.iter().copied().reduce(|all, rect| all.union(rect)) else {
        return (layout, [Sizing::Fixed; 2]);
    };
    let count = children.len();
    // The gaps if the layers were in one line. The other direction has a smaller one,
    // because there they lie next to each other.
    let gap = |total: f64, used: f64| (total - used) / (count.max(2) - 1) as f64;
    let across = gap(area.width(), children.iter().map(Rect::width).sum());
    let down = gap(area.height(), children.iter().map(Rect::height).sum());
    if down > across {
        layout.direction = Direction::Column;
    }
    if count > 1 {
        layout.gap = Gap::Fixed(across.max(down).round().max(0.0));
    }

    let start = area.origin().to_vec2();
    let end = frame.size.to_vec2() - draftnook_doc::kurbo::Vec2::new(area.x1, area.y1);
    let hugs = |start: f64, end: f64| start >= 0.0 && (start - end).abs() < TOLERANCE;
    let sizing = [hugs(start.x, end.x), hugs(start.y, end.y)].map(|hugs| match hugs {
        true => Sizing::Hug,
        false => Sizing::Fixed,
    });
    let (x, y) = (start.x.round().max(0.0), start.y.round().max(0.0));
    layout.padding = [y, x, y, x];

    let align = |start: fn(&Rect) -> f64, end: fn(&Rect) -> f64| {
        let is_same = |get: &dyn Fn(&Rect) -> f64| {
            let first = get(&children[0]);
            children
                .iter()
                .all(|rect| (get(rect) - first).abs() < TOLERANCE)
        };
        if is_same(&start) {
            Align::Start
        } else if is_same(&|rect| (start(rect) + end(rect)) / 2.0) {
            Align::Center
        } else if is_same(&end) {
            Align::End
        } else {
            Align::Start
        }
    };
    layout.align = match layout.direction {
        Direction::Row => Alignment {
            vertical: align(|rect| rect.y0, |rect| rect.y1),
            ..Alignment::default()
        },
        Direction::Column => Alignment {
            horizontal: align(|rect| rect.x0, |rect| rect.x1),
            ..Alignment::default()
        },
    };
    (layout, sizing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::Color;
    use draftnook_doc::kurbo::{Point, Size};

    fn guessed(children: &[(f64, f64, f64, f64)], size: (f64, f64)) -> (AutoLayout, [Sizing; 2]) {
        let rects = children.iter().map(|(x, y, width, height)| {
            Rect::from_origin_size(Point::new(*x, *y), Size::new(*width, *height))
        });
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let frame = Node::frame(page, "Frame", Size::from(size).to_rect());
        guess(&rects.collect::<Vec<_>>(), &frame)
    }

    #[test]
    fn the_settings_follow_from_the_places() {
        // An icon and a label, centered in a button.
        let (layout, sizing) = guessed(
            &[(12.0, 8.0, 24.0, 24.0), (44.0, 12.0, 60.0, 16.0)],
            (116.0, 40.0),
        );
        assert_eq!(layout.direction, Direction::Row);
        assert_eq!(layout.gap, Gap::Fixed(8.0));
        assert_eq!(layout.padding, [8.0, 12.0, 8.0, 12.0]);
        assert_eq!(layout.align.vertical, Align::Center);
        assert_eq!(sizing, [Sizing::Hug; 2]);

        // Wide entries of a list on a screen with free space below.
        let entries = [(16.0, 80.0, 300.0, 40.0), (16.0, 20.0, 200.0, 40.0)];
        let (layout, sizing) = guessed(&entries, (332.0, 800.0));
        assert_eq!(layout.direction, Direction::Column);
        assert_eq!(layout.gap, Gap::Fixed(20.0));
        assert_eq!(layout.align.horizontal, Align::Start);
        assert_eq!(sizing, [Sizing::Hug, Sizing::Fixed]);

        // Layers on top of each other have no gap.
        let entries = [(0.0, 0.0, 50.0, 50.0), (10.0, 5.0, 50.0, 50.0)];
        assert_eq!(guessed(&entries, (60.0, 55.0)).0.gap, Gap::Fixed(0.0));
    }

    /// Two rectangles on the page, the right one first.
    fn editor() -> (Editor, NodeId, NodeId) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut add = |x: f64| {
            let rect = Rect::new(x, 100.0, x + 40.0, 120.0);
            let node = Node::rectangle(page, "Item", rect, Color::hex(0));
            document.add_node(node).unwrap()
        };
        let (right, left) = (add(150.0), add(100.0));
        (Editor::new(document), left, right)
    }

    fn places(editor: &Editor, nodes: &[NodeId]) -> Vec<Rect> {
        let items = nodes.iter().map(|id| editor.scene().item(*id).unwrap());
        items.map(draftnook_scene::SceneItem::bounds).collect()
    }

    #[test]
    fn a_selection_becomes_a_row_and_back() {
        let (mut editor, left, right) = editor();
        let before = places(&editor, &[left, right]);
        editor.selection = vec![left, right];
        editor.run(Command::AddAutoLayout);
        let frame = editor.selection[0];
        let node = editor.document.node(frame).unwrap();
        assert_eq!(node.children, [left, right]);
        assert_eq!(node.layout.as_ref().unwrap().gap, Gap::Fixed(10.0));
        assert_eq!(node.sizing, [Sizing::Hug; 2]);
        assert_eq!(places(&editor, &[left, right]), before);

        // The place in the source is outdated now.
        editor.select(left);
        editor.commit(vec![Op::Set {
            node: left,
            prop: Prop::Size(Size::new(100.0, 20.0)),
        }]);
        editor.select(frame);
        let grown = places(&editor, &[left, right]);
        assert_eq!(grown[1].x0, 210.0);
        editor.run(Command::RemoveAutoLayout);
        assert_eq!(places(&editor, &[left, right]), grown);
        assert_eq!(
            editor.source.node(right).unwrap().transform.position.x,
            110.0
        );
        for _ in 0..3 {
            editor.run(Command::Undo);
        }
        assert_eq!(places(&editor, &[left, right]), before);
        assert!(editor.document.node(frame).is_none());
        assert!(!editor.is_enabled(Command::Undo));
    }

    #[test]
    fn filling_changes_a_hugging_frame_only_if_nothing_else_is_there() {
        let (mut editor, left, right) = editor();
        editor.selection = vec![left, right];
        editor.run(Command::AddAutoLayout);
        let frame = editor.selection[0];
        let sizing = |editor: &Editor, id| editor.document.node(id).unwrap().sizing[1];
        editor.select(left);
        assert_eq!(editor.sizings(1), [Sizing::Fixed, Sizing::Fill]);
        editor.commit(editor.set_sizing(1, Sizing::Fill));
        assert_eq!(sizing(&editor, left), Sizing::Fill);
        assert_eq!(sizing(&editor, frame), Sizing::Hug);
        editor.select(right);
        editor.commit(editor.set_sizing(1, Sizing::Fill));
        assert_eq!(sizing(&editor, frame), Sizing::Fixed);
        assert_eq!(editor.document.node(frame).unwrap().size.height, 20.0);
        // Outside, there is nothing to fill.
        editor.move_layers(&[right], Parent::Page(editor.page()), 0);
        assert_eq!(sizing(&editor, right), Sizing::Fixed);
        assert_eq!(editor.sizings(1), [Sizing::Fixed]);
    }

    #[test]
    fn a_text_has_the_same_words_for_its_size() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let kind = NodeKind::Text(TextContent::new("Text"));
        let node = Node::new(page, "Text", Rect::ZERO, kind);
        let id = document.add_node(node).unwrap();
        let mut editor = Editor::new(document);
        editor.select(id);
        let mut set = |axis, sizing| {
            editor.commit(editor.set_sizing(axis, sizing));
            sizing_of(editor.document.node(id).unwrap())
        };
        use Sizing::{Fixed, Hug};
        assert_eq!(set(0, Fixed), [Fixed, Hug]);
        assert_eq!(set(1, Fixed), [Fixed, Fixed]);
        assert_eq!(set(1, Hug), [Fixed, Hug]);
        assert_eq!(set(0, Hug), [Hug, Hug]);
    }
}
