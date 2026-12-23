//! Putting imported files on the page.

use draftnook_doc::kurbo::{Point, Rect, Size, Vec2};
use draftnook_doc::{Document, Fill, Node, NodeId, Parent};

use crate::clipboard::Copied;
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
            for id in document.used_assets() {
                if let Some(asset) = document.asset(id) {
                    self.source.add_asset(asset.clone());
                }
            }
            let pages = document.pages().iter();
            let nodes: Vec<_> = pages.flat_map(|page| page.children.clone()).collect();
            for id in nodes {
                let copy = document.subtree(id);
                let copy = copy.and_then(|copy| self.source.renumber(&copy).ok());
                let Some(mut subtree) = copy else {
                    continue;
                };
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
                (page, self.document.children(page).map_or(0, <[_]>::len))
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

    fn place_target(&self, at: Option<Point>) -> Option<(Parent, usize)> {
        let Some(at) = at else {
            return self.paste_target(PastePlace::Center, false);
        };
        let parent = self.container_at(self.scene(), self.page_point(at), &[], false);
        let children = self.document.children(parent)?;
        Some((parent, children.len()))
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
        match parent {
            Parent::Node(id) => self.document.node(id).map(|node| node.size),
            Parent::Page(_) => None,
        }
        .unwrap_or_else(|| {
            let canvas = self.canvas_size().to_rect();
            let area = Rect::from_points(
                self.view.to_page(Point::ORIGIN),
                self.view.to_page(Point::new(canvas.x1, canvas.y1)),
            );
            area.size() * 0.8
        })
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
}
