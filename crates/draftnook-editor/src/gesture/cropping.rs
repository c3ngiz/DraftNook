//! Choosing which part of a picture its layer shows. The frame and the picture behind it
//! can be moved separately.

use draftnook_doc::kurbo::{Affine, Point, Rect, Shape, Size, Vec2};
use draftnook_doc::{Document, Fill, ImageMode, NodeId, NodeKind, Op, Paint, Prop, Transform};
use draftnook_scene::{Scene, SceneItem};

use super::{Action, Gesture, HANDLE_REACH};
use crate::Editor;
use crate::resize::Handle;

/// How visible the parts outside of the frame are.
const HIDDEN_OPACITY: f64 = 0.35;

/// The entire picture, of which the layer shows a part.
#[derive(Debug, Clone, PartialEq)]
pub struct Crop {
    node: NodeId,
    /// The place of the picture among the fills.
    fill: usize,
    /// Leads from the layer to the page.
    pub transform: Affine,
    /// Where the picture lies, in the coordinates of the layer.
    pub area: Rect,
    layer: Size,
}

impl Editor {
    pub(crate) fn can_crop(&self, id: NodeId) -> bool {
        crop(&self.document, self.scene(), id).is_some()
    }

    /// The change of the scene makes the hidden parts visible.
    pub(crate) fn start_crop(&mut self, id: NodeId) {
        self.cropping = Some(id);
        self.selection = vec![id];
        self.refresh();
    }

    pub(crate) fn stop_crop(&mut self) {
        if self.cropping.take().is_some() {
            self.refresh();
        }
    }

    /// Ends when anything else is selected, no matter how.
    pub(crate) fn check_crop(&mut self) {
        if let Some(id) = self.cropping
            && (self.selection != [id] || !self.can_crop(id))
        {
            self.stop_crop();
        }
    }

    /// What the canvas shows of the crop.
    pub fn crop(&self) -> Option<Crop> {
        crop(self.shown(), self.scene(), self.cropping?)
    }

    /// The action for a press while cropping. `None` ends it.
    pub(super) fn press_crop(&self, screen: Point) -> Option<Action> {
        let crop = self.crop()?;
        if let Some(handle) = self.handle_at(screen) {
            return Some(Action::Resize { handle });
        }
        let point = crop.transform.inverse() * self.view.to_page(screen);
        let reach = HANDLE_REACH / self.view.zoom();
        let from_corner = (point - crop.area.origin()).to_point();
        let corner = Handle::at(from_corner, crop.area.size(), reach)
            .filter(|handle| handle.x != 0 && handle.y != 0);
        let is_inside = crop.area.contains(point) || crop.layer.to_rect().contains(point);
        (corner.is_some() || is_inside).then_some(Action::Crop { corner })
    }

    /// Moves the picture, or scales it from one corner. The opposite corner stays.
    pub(super) fn drag_crop(&self, gesture: &Gesture, corner: Option<Handle>) -> Option<Vec<Op>> {
        let crop = crop(&self.document, &gesture.before, self.cropping?)?;
        let to_layer = |screen| crop.transform.inverse() * self.view.to_page(screen);
        let distance = to_layer(gesture.now) - to_layer(gesture.start);
        let area = match corner {
            None => crop.area + distance,
            Some(corner) => scale(crop.area, corner, distance),
        };
        Some(vec![self.show_part(&crop, area, crop.layer)?])
    }

    /// Resizing the frame leaves the picture where it is on the page.
    pub(super) fn resize_crop(&self, transform: Transform, size: Size) -> Option<Op> {
        let crop = crop(&self.document, self.scene(), self.cropping?)?;
        let node = self.document.node(crop.node)?;
        let old = node.transform.to_affine(node.size);
        let area = transform.to_affine(size).inverse() * old;
        self.show_part(&crop, area.transform_rect_bbox(crop.area), size)
    }

    fn show_part(&self, crop: &Crop, area: Rect, layer: Size) -> Option<Op> {
        let mut fills = self.document.node(crop.node)?.fills.clone();
        let Paint::Image { mode, .. } = &mut fills.get_mut(crop.fill)?.paint else {
            return None;
        };
        *mode = ImageMode::showing(area, layer);
        Some(Op::Set {
            node: crop.node,
            prop: Prop::Fills(fills),
        })
    }
}

fn crop(document: &Document, scene: &Scene, id: NodeId) -> Option<Crop> {
    let node = document.node(id)?;
    // The picture in front of the others.
    let is_picture = |fill: &Fill| fill.visible && fill.asset().is_some();
    let fill = node.fills.iter().rposition(is_picture)?;
    let Paint::Image { asset, mode } = node.fills[fill].paint else {
        return None;
    };
    let asset = document.asset(asset)?;
    let item = scene.item(id)?;
    let picture = Size::new(asset.width.into(), asset.height.into());
    let area = mode.area(picture, node.size);
    let is_usable = area.area() > 0.0 && !matches!(node.kind, NodeKind::Text(_));
    is_usable.then_some(Crop {
        node: id,
        fill,
        transform: item.transform,
        area,
        layer: node.size,
    })
}

fn scale(area: Rect, corner: Handle, distance: Vec2) -> Rect {
    let direction = Vec2::new(
        f64::from(corner.x) * area.width(),
        f64::from(corner.y) * area.height(),
    );
    // Only the movement along the diagonal counts, so the picture keeps its proportions.
    let factor = 1.0 + distance.dot(direction) / direction.hypot2();
    let size = area.size() * factor.max(0.01);
    let side = |side: i8, start: f64, end: f64, length: f64| match side {
        -1 => end - length,
        _ => start,
    };
    let x = side(corner.x, area.x0, area.x1, size.width);
    let y = side(corner.y, area.y0, area.y1, size.height);
    Rect::from_origin_size((x, y), size)
}

/// Adds the entire picture in front of everything. Where it lies on the visible part of
/// itself, it changes nothing.
pub(crate) fn add_hidden_part(document: &Document, scene: &mut Scene, id: NodeId) {
    let Some(crop) = crop(document, scene, id) else {
        return;
    };
    let Some(item) = scene.item(id) else {
        return;
    };
    let transform = crop.transform * Affine::translate(crop.area.origin().to_vec2());
    let size = crop.area.size();
    let mut fill = item.fills[crop.fill].clone();
    fill.opacity *= HIDDEN_OPACITY;
    if let Paint::Image { mode, .. } = &mut fill.paint {
        *mode = ImageMode::Fill;
    }
    let path = size.to_rect().to_path(0.1);
    let hidden = SceneItem {
        transform,
        size,
        path,
        fills: vec![fill],
        strokes: vec![],
        clip: false,
        is_combined: false,
        end: scene.items.len() + 1,
        extent: transform.transform_rect_bbox(size.to_rect()),
        ..item.clone()
    };
    scene.items.push(hidden);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers};
    use draftnook_doc::{Asset, Color, ImageFormat, Node, Parent};

    const NONE: Modifiers = Modifiers::NONE;

    /// A picture of 200 x 100 behind a frame of 100 x 100 at (100, 100). The right and
    /// the left quarter are hidden.
    fn cropping() -> (Editor, NodeId) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let asset = document.add_asset(Asset {
            format: ImageFormat::Png,
            width: 200,
            height: 100,
            bytes: [].into(),
        });
        let rect = Rect::new(100.0, 100.0, 200.0, 200.0);
        let mut node = Node::rectangle(page, "Image", rect, Color::hex(0));
        let mode = ImageMode::Fill;
        node.fills[0].paint = Paint::Image { asset, mode };
        let id = document.add_node(node).unwrap();
        let mut editor = Editor::new(document);
        editor.set_canvas_size(Size::new(500.0, 400.0));
        editor.view = crate::View::default();
        editor.double_click((150.0, 150.0).into());
        (editor, id)
    }

    fn drag(editor: &mut Editor, start: (f64, f64), end: (f64, f64)) {
        editor.pointer_down(start.into(), NONE);
        editor.pointer_move(end.into(), NONE);
        editor.pointer_up();
    }

    /// The picture on the page.
    fn area(editor: &Editor) -> Rect {
        let crop = editor.crop().unwrap();
        crop.transform.transform_rect_bbox(crop.area)
    }

    fn frame(editor: &Editor) -> Rect {
        let node = editor.document().node(editor.selection()[0]).unwrap();
        Rect::from_origin_size(node.transform.position, node.size)
    }

    #[test]
    fn the_picture_moves_behind_its_frame() {
        let (mut editor, _) = cropping();
        assert_eq!(area(&editor), Rect::new(50.0, 100.0, 250.0, 200.0));
        assert_eq!(editor.scene().items.len(), 2, "the hidden part is visible");
        drag(&mut editor, (150.0, 150.0), (170.0, 160.0));
        assert_eq!(area(&editor), Rect::new(70.0, 110.0, 270.0, 210.0));
        assert_eq!(frame(&editor), Rect::new(100.0, 100.0, 200.0, 200.0));
        editor.run(Command::Undo);
        assert_eq!(area(&editor), Rect::new(50.0, 100.0, 250.0, 200.0));
    }

    #[test]
    fn frame_and_picture_change_their_size_separately() {
        let (mut editor, _) = cropping();
        drag(&mut editor, (200.0, 150.0), (150.0, 150.0));
        assert_eq!(frame(&editor), Rect::new(100.0, 100.0, 150.0, 200.0));
        assert_eq!(area(&editor), Rect::new(50.0, 100.0, 250.0, 200.0));
        // Twice as large from its bottom right corner.
        drag(&mut editor, (250.0, 200.0), (450.0, 300.0));
        assert_eq!(area(&editor), Rect::new(50.0, 100.0, 450.0, 300.0));
        assert_eq!(frame(&editor), Rect::new(100.0, 100.0, 150.0, 200.0));
    }

    #[test]
    fn a_crop_keeps_its_section_when_the_layer_grows() {
        let (mut editor, id) = cropping();
        drag(&mut editor, (150.0, 150.0), (170.0, 150.0));
        editor.cancel();
        assert!(editor.crop().is_none());
        assert_eq!(editor.scene().items.len(), 1);
        let mode = |editor: &Editor| editor.document().node(id).unwrap().fills.clone();
        let before = mode(&editor);
        drag(&mut editor, (200.0, 200.0), (400.0, 300.0));
        assert_eq!(frame(&editor), Rect::new(100.0, 100.0, 400.0, 300.0));
        assert_eq!(mode(&editor), before);
    }

    #[test]
    fn a_click_somewhere_else_ends_the_crop() {
        let (mut editor, id) = cropping();
        drag(&mut editor, (10.0, 10.0), (10.0, 10.0));
        assert!(editor.crop().is_none());
        editor.start_crop(id);
        editor.selection.clear();
        editor.set_canvas_size(Size::new(500.0, 400.0));
        assert!(editor.crop().is_none());
    }
}
