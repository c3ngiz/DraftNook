//! Putting imported files on the page.

use std::collections::BTreeMap;

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Shape, Size, Vec2};
use draftnook_doc::{
    Color, Constraint, Document, Fill, FillRule, Node, NodeId, NodeKind, Parent, Subtree,
};

use crate::clipboard::Copied;
use crate::gesture::fitted;
use crate::{Editor, PastePlace};

/// Between several files that are placed together.
const GAP: f64 = 20.0;

impl Editor {
    /// Adds the layers of these documents side by side, as one undo step. Without a
    /// point on the canvas, they go to the middle of the selected frame or the canvas.
    pub fn place(&mut self, documents: Vec<Document>, at: Option<Point>) {
        if self.is_dragging() || self.dev_mode {
            return;
        }
        self.finish_typing();
        let Some((parent, index)) = self.place_target(at) else {
            return;
        };
        let room = self.room(parent);
        let mut layers = vec![];
        let mut x = 0.0;
        for document in documents {
            for mut subtree in self.layers_from(&document) {
                if let Some(node) = subtree.nodes.get_mut(&subtree.root) {
                    if is_picture(node) {
                        node.size = fit(node.size, room);
                    }
                    node.transform.position = Point::new(x, 0.0);
                    x += node.size.width + GAP;
                }
                let origin = Point::ZERO;
                layers.push(Copied {
                    subtree,
                    plain: None,
                    origin,
                });
            }
        }
        self.place_layers(layers, x - GAP, parent, index, at);
    }

    /// Copies of all layers of another document, ready to be inserted here. Their images are
    /// added right away, but are saved only if a layer uses them.
    pub fn layers_from(&mut self, document: &Document) -> Vec<Subtree> {
        for id in document.used_assets() {
            if let Some(asset) = document.asset(id) {
                self.source.add_asset(asset.clone());
            }
        }
        let pages = document.pages().iter();
        let layers = pages.flat_map(|page| &page.children);
        let layers = layers.filter_map(|id| document.subtree(*id));
        layers
            .filter_map(|layer| self.source.renumber(&layer).ok())
            .collect()
    }

    /// Adds an instance of this component.
    pub fn place_component(&mut self, component: NodeId, at: Option<Point>) {
        if self.is_dragging() {
            return;
        }
        self.finish_typing();
        let (Some(target), Some(mut subtree)) = (self.place_target(at), self.copy_of(component))
        else {
            return;
        };
        // Not into itself, but in front of everything.
        let is_inside = matches!(target.0, Parent::Node(id)
            if id == component || self.source.contains(component, id));
        let (parent, index) = match is_inside {
            true => {
                let page = Parent::Page(self.page);
                (page, self.front_of(page))
            }
            false => target,
        };
        let mut width = 0.0;
        if let Some(node) = subtree.nodes.get_mut(&subtree.root) {
            node.transform.position = Point::ZERO;
            width = node.size.width;
        }
        let layer = Copied {
            subtree,
            plain: None,
            origin: Point::ZERO,
        };
        self.place_layers(vec![layer], width, parent, index, at);
    }

    /// Places a vector icon inside a `size × size` transparent frame so icons keep
    /// uniform bounds in auto layout and scale cleanly when resized.
    pub fn place_icon(
        &mut self,
        name: &str,
        shape: BezPath,
        size: f64,
        color: Color,
        at: Option<Point>,
    ) {
        if self.is_dragging() || self.dev_mode || !size.is_finite() || size <= 0.0 {
            return;
        }
        let bounds = shape.bounding_box();
        let max_dim = bounds.width().max(bounds.height());
        if shape.elements().is_empty() || max_dim <= 0.0 {
            return;
        }
        self.finish_typing();
        let Some((parent, index)) = self.place_target(at) else {
            return;
        };
        // Keep natural visual proportions within the 1 × 1 em-box, clamping oversized glyphs.
        let scale = if max_dim > 1.0 { size / max_dim } else { size };
        let (outline, area) = fitted(Affine::scale(scale) * shape, FillRule::NonZero);
        if area.width() <= 0.0 && area.height() <= 0.0 {
            return;
        }
        let frame_id = self.source.reserve_id();
        let path_id = self.source.reserve_id();
        let frame_rect = Rect::from_origin_size(Point::ZERO, Size::new(size, size));
        let mut frame = Node::new(parent, name, frame_rect, NodeKind::Frame { clip: false });
        frame.children = vec![path_id];

        let offset = Point::new((size - area.width()) / 2.0, (size - area.height()) / 2.0);
        let path_rect = Rect::from_origin_size(offset, area.size());
        let mut vector = Node::shape(
            Parent::Node(frame_id),
            "Vector",
            path_rect,
            color,
            NodeKind::Path(outline),
        );
        vector.constraints = [Constraint::Scale, Constraint::Scale];

        let subtree = Subtree {
            root: frame_id,
            nodes: BTreeMap::from([(frame_id, frame), (path_id, vector)]),
        };
        let layer = Copied {
            subtree,
            plain: None,
            origin: Point::ZERO,
        };
        self.place_layers(vec![layer], size, parent, index, at);
    }

    fn place_target(&self, at: Option<Point>) -> Option<(Parent, usize)> {
        let Some(at) = at else {
            return self.paste_target(PastePlace::Center, false);
        };
        let parent = self.container_at(self.scene(), self.page_point(at), &[], false);
        Some((parent, self.front_of(parent)))
    }

    /// Centers the layers, which start at (0, 0), around a point on the canvas.
    fn place_layers(
        &mut self,
        layers: Vec<Copied>,
        width: f64,
        parent: Parent,
        index: usize,
        at: Option<Point>,
    ) {
        let distance = match at.map(|at| self.page_point(at)) {
            Some(point) => {
                let size = Vec2::new(width, tallest(&layers));
                (point - size / 2.0).round().to_vec2()
            }
            None => self.paste_distance(&layers, parent, PastePlace::Center),
        };
        self.insert_new(layers, parent, index, |_| distance);
    }

    /// How large a new picture can be, so that it does not hide everything else.
    fn room(&self, parent: Parent) -> Size {
        let frame = parent.node().and_then(|id| self.document.node(id));
        frame.map_or_else(|| self.visible_area().size() * 0.8, |node| node.size)
    }
}

fn tallest(layers: &[Copied]) -> f64 {
    let sizes = layers.iter().filter_map(|layer| layer.subtree.measured());
    sizes.map(|node| node.size.height).fold(0.0, f64::max)
}

fn is_picture(node: &Node) -> bool {
    node.children.is_empty() && node.fills.iter().any(|fill: &Fill| fill.asset().is_some())
}

/// Smaller, but never larger, with the same proportions.
fn fit(size: Size, room: Size) -> Size {
    let scale = (room.width / size.width).min(room.height / size.height);
    if scale < 1.0 && scale > 0.0 {
        (size * scale).round().max(Size::new(1.0, 1.0))
    } else {
        size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Asset, Color, ImageFormat, ImageMode, Paint};

    fn picture(width: u32, height: u32) -> Document {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let asset = document.add_asset(Asset {
            format: ImageFormat::Png,
            width,
            height,
            bytes: [width as u8, height as u8].as_slice().into(),
        });
        let rect = Rect::new(0.0, 0.0, width.into(), height.into());
        let mut node = Node::rectangle(page, "Image", rect, Color::hex(0));
        let mode = ImageMode::Fill;
        node.fills[0].paint = Paint::Image { asset, mode };
        document.add_node(node).unwrap();
        document
    }

    #[test]
    fn a_component_is_never_placed_in_itself() {
        let mut editor = editor();
        let page = Parent::Page(editor.page());
        let mut node = Node::frame(page, "Card", Rect::new(0.0, 0.0, 200.0, 100.0));
        node.component = Some(draftnook_doc::Component::default());
        let card = editor.source.add_node(node).unwrap();
        editor.refresh();
        // On the component, on free space, and in the middle with the component selected.
        for at in [Some((50.0, 50.0)), Some((600.0, 500.0)), None] {
            editor.select(card);
            editor.place_component(card, at.map(Point::from));
            let instance = editor.document.node(editor.selection[0]).unwrap();
            assert_eq!(instance.parent, page);
            assert_eq!(instance.size, Size::new(200.0, 100.0));
            if let Some((x, y)) = at {
                assert_eq!(instance.transform.position, Point::new(x - 100.0, y - 50.0));
            }
        }
        assert_eq!(editor.document.pages()[0].children.len(), 4);
    }

    /// Without layers, the view shows the point (0, 0) in the top left corner.
    fn editor() -> Editor {
        let mut document = Document::new();
        document.add_page("Page 1");
        let mut editor = Editor::new(document);
        editor.set_canvas_size(Size::new(1000.0, 800.0));
        editor.view = crate::View::default();
        editor
    }

    fn rects(editor: &Editor) -> Vec<Rect> {
        editor.selected_items().map(|item| item.bounds()).collect()
    }

    #[test]
    fn files_lie_side_by_side_and_large_pictures_shrink() {
        let mut editor = editor();
        let files = || vec![picture(100, 50), picture(4000, 1000)];
        editor.place(files(), Some(Point::new(500.0, 400.0)));
        let expected = [
            Rect::new(40.0, 300.0, 140.0, 350.0),
            Rect::new(160.0, 300.0, 960.0, 500.0),
        ];
        assert_eq!(rects(&editor), expected);
        editor.place(files(), None);
        assert_eq!(rects(&editor), expected);
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert!(editor.scene().items.is_empty());
    }

    #[test]
    fn a_picture_dropped_on_a_frame_goes_inside() {
        let mut editor = editor();
        editor.add_frame("Frame", Size::new(200.0, 200.0));
        let frame = editor.selection()[0];
        editor.place(vec![picture(400, 100)], Some(Point::new(500.0, 400.0)));
        let node = editor.document.node(editor.selection()[0]).unwrap();
        assert_eq!(node.parent, Parent::Node(frame));
        assert_eq!(rects(&editor), [Rect::new(400.0, 375.0, 600.0, 425.0)]);
    }

    #[test]
    fn copied_pictures_reach_another_window() {
        let mut source = editor();
        source.place(vec![picture(40, 10)], None);
        let text = source.copy().unwrap();
        let mut target = editor();
        target.paste(&text, PastePlace::Center);
        let node = target.document.node(target.selection()[0]).unwrap();
        let asset = node.assets().next().unwrap();
        assert_eq!(*target.document.asset(asset).unwrap().bytes, [40, 10]);
        // The size of the picture is text that anyone could have changed.
        for wrong in ["\"width\":0,\"height\":10,\"data\"", "\"other\""] {
            let text = text.replace("\"width\":40,\"height\":10,\"data\"", wrong);
            let mut target = editor();
            target.paste(&text, PastePlace::Center);
            target.document.validate().unwrap();
        }
    }

    #[test]
    fn icons_are_placed_in_square_frames_with_scaled_paths() {
        let mut editor = editor();
        let mut shape = BezPath::new();
        shape.move_to((0.1, 0.2));
        shape.line_to((0.9, 0.2));
        shape.line_to((0.5, 0.8));
        shape.close_path();

        editor.place_icon(
            "sparkles",
            shape,
            24.0,
            Color::hex(0xF59E0B),
            Some(Point::new(200.0, 150.0)),
        );
        assert_eq!(editor.selection().len(), 1);
        let frame_id = editor.selection()[0];
        let frame = editor.document.node(frame_id).unwrap();
        assert_eq!(frame.name, "sparkles");
        assert_eq!(frame.size, Size::new(24.0, 24.0));
        assert!(frame.fills.is_empty());
        assert_eq!(frame.children.len(), 1);
        assert_eq!(
            frame.transform.position,
            Point::new(200.0 - 12.0, 150.0 - 12.0)
        );

        let vector = editor.document.node(frame.children[0]).unwrap();
        assert_eq!(vector.parent, Parent::Node(frame_id));
        assert_eq!(vector.constraints, [Constraint::Scale, Constraint::Scale]);
        assert!(matches!(vector.kind, NodeKind::Path(_)));
        assert_eq!(vector.fills, vec![Fill::solid(Color::hex(0xF59E0B))]);
        assert!(vector.size.width <= 24.0 && vector.size.height <= 24.0);

        editor.run(Command::Undo);
        assert!(editor.scene().items.is_empty());
    }

    #[test]
    fn icon_padding_and_ink_both_move_the_wrapper() {
        use crate::Modifiers;
        let mut editor = editor();
        let shape = Rect::new(0., 0., 1., 0.5).to_path(0.1);
        editor.place_icon(
            "line",
            shape,
            48.,
            Color::hex(0),
            Some(Point::new(100., 100.)),
        );
        let icon = editor.selection()[0];
        let path = editor.document.node(icon).unwrap().children[0];
        let plain = Modifiers::NONE;
        editor.selection.clear();
        for at in [Point::new(100., 85.), Point::new(100., 100.)] {
            assert_eq!(editor.hovered_layer(at, plain), Some(icon));
            editor.pointer_down(at, plain);
            editor.pointer_move((200., 150.).into(), plain);
            editor.pointer_up();
            assert_eq!(editor.selection(), &[icon]);
            assert_eq!(
                editor.document.node(path).unwrap().parent,
                Parent::Node(icon)
            );
            editor.run(Command::Undo);
        }
        let deep = Modifiers {
            ctrl: true,
            ..plain
        };
        editor.pointer_down((100., 100.).into(), deep);
        editor.pointer_up();
        assert_eq!(editor.selection(), &[path]);
        let original = editor.document.node(path).unwrap().transform;
        editor.pointer_down((100., 100.).into(), deep);
        editor.pointer_move((250., 150.).into(), deep);
        editor.pointer_up();
        assert_eq!(editor.selection(), &[icon]);
        assert_eq!(editor.document.node(path).unwrap().transform, original);
        assert_eq!(
            editor.document.node(path).unwrap().parent,
            Parent::Node(icon)
        );
    }

    #[test]
    fn empty_icon_shape_is_ignored() {
        let mut editor = editor();
        editor.place_icon("empty", BezPath::new(), 24.0, Color::hex(0xFFFFFF), None);
        assert!(editor.scene().items.is_empty());
    }
}
