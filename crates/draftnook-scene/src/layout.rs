//! Auto layout: calculates where the children of a frame lie.
//!
//! The results are never saved, because they follow from the rest of the document. The
//! editor works with a second document that contains them, see `laid_out`.

use crate::text::fitted_node;
use draftnook_doc::kurbo::{Point, Size};
use draftnook_doc::{
    Align, Alignment, AutoLayout, Direction, Document, Gap, Limits, Node, NodeId, NodeKind, Op,
    Prop, Sizing, TextContent, TextSizing, Track,
};
use draftnook_text::Fonts;
use taffy::prelude::{
    AlignContent, AlignItems, AlignSelf, AvailableSpace, Display, FlexDirection, FlexWrap,
    JustifyContent, LengthPercentage, TaffyTree, auto, fr, length, line, minmax, span,
};
use taffy::{Baselines, GridTemplateComponent, Rect, Style, TaffyResult, compute_leaf_layout};

/// The same document with the content of all instances, and every layer has its real place.
pub fn laid_out(source: &Document, fonts: &Fonts) -> Document {
    let mut document = source.resolved();
    fit_instance_texts(&mut document, fonts);
    let tops = document.pages().iter().flat_map(|page| &page.children);
    let all: Vec<_> = tops
        .flat_map(|id| document.with_descendants(*id))
        .filter(|id| is_root(&document, *id))
        .collect();
    // The inner ones first: a group is as large as the layouts inside of it.
    for root in all.into_iter().rev() {
        arrange_inside(&mut document, root, fonts);
    }
    follow_frames(source, &mut document, fonts);
    document
}

/// Calculates one auto layout, and those directly inside of it.
fn arrange_inside(document: &mut Document, root: NodeId, fonts: &Fonts) {
    let mut tree = Tree::new(fonts);
    // Can only fail for nodes that are not in the tree.
    for op in tree.calculate(document, root).unwrap_or_default() {
        // Fails for positions beyond the limit. Such a layer stays where it is.
        _ = document.apply(op);
    }
}

/// An instance, a variable or an auto layout can give a frame another size than the one it
/// was designed with. The layers inside follow, as their constraints say.
fn follow_frames(source: &Document, document: &mut Document, fonts: &Fonts) {
    let tops = document.pages().iter().flat_map(|page| &page.children);
    let mut open: Vec<_> = tops.copied().collect();
    // From the outside in, because a frame that follows changes its own content.
    while let Some(id) = open.pop() {
        let Some(node) = document.node(id) else {
            continue;
        };
        let new = node.size;
        open.extend(&node.children);
        let designed = designed_size(source, document, id);
        let Some(old) = designed.filter(|old| node.is_frame() && *old != new) else {
            continue;
        };
        for (id, transform, size) in document.followed(id, old, new) {
            let Some(node) = document.node(id) else {
                continue;
            };
            let is_resized = node.size != size;
            let is_layout = node.auto_layout().is_some();
            let mut props = vec![Prop::Transform(transform), Prop::Size(size)];
            if node.size.width != size.width
                && let NodeKind::Text(content) = &node.kind
                && content.sizing == TextSizing::AutoWidth
            {
                props.push(Prop::Kind(NodeKind::Text(with_lines(content))));
            }
            for prop in props {
                _ = document.apply(Op::Set { node: id, prop });
            }
            if is_resized && is_layout {
                arrange_inside(document, id, fonts);
            } else if is_resized {
                fit_text(document, id, fonts);
            }
        }
    }
}

/// The size of a frame where its layers have exactly the places in the document.
fn designed_size(source: &Document, document: &Document, id: NodeId) -> Option<Size> {
    let original = match document.origin(id) {
        Some(origin) => match &origin.shows {
            Some(instance) => instance.component,
            None => *origin.path.last()?,
        },
        None => id,
    };
    source.node(original).map(|node| node.size)
}

/// A text in an instance can be another one than in the component. The editor takes care of
/// all other texts.
fn fit_instance_texts(document: &mut Document, fonts: &Fonts) {
    let ids: Vec<_> = document.ids_inside_instances().collect();
    for id in ids {
        fit_text(document, id, fonts);
    }
}

fn fit_text(document: &mut Document, id: NodeId, fonts: &Fonts) {
    let fitted = document.node(id).and_then(|node| fitted_node(fonts, node));
    if let Some((transform, size)) = fitted {
        for prop in [Prop::Transform(transform), Prop::Size(size)] {
            _ = document.apply(Op::Set { node: id, prop });
        }
    }
}

/// The visible children that a layout arranges.
fn arranged<'a>(document: &'a Document, frame: &'a Node) -> impl Iterator<Item = &'a Node> {
    let children = frame.children.iter().filter_map(|id| document.node(*id));
    children.filter(|node| node.visible && !node.absolute)
}

/// What decides about the size of a node. Settings without a meaning count as fixed.
fn sizing(document: &Document, node: &Node) -> [Sizing; 2] {
    let is_inside = document.layout_around(node).is_some();
    // A text that fills the width breaks its lines there, and needs a new height.
    let has_lines = matches!(&node.kind, NodeKind::Text(text) if text.sizing != TextSizing::Fixed)
        && is_inside
        && node.sizing[0] == Sizing::Fill;
    let axis = |axis: usize| match node.sizing[axis] {
        Sizing::Fixed | Sizing::Hug if axis == 1 && has_lines => Sizing::Hug,
        Sizing::Hug if node.auto_layout().is_none() => Sizing::Fixed,
        Sizing::Hug if has_fixed_track(node, axis) => Sizing::Hug,
        // With nothing but children that want to fill it, a frame would have no size.
        Sizing::Hug => {
            let mut children = arranged(document, node).peekable();
            let is_filled = children.peek().is_some()
                && children.all(|child| child.sizing[axis] == Sizing::Fill);
            if is_filled {
                Sizing::Fixed
            } else {
                Sizing::Hug
            }
        }
        // For a turned layer, it is not clear which side should fill the frame.
        Sizing::Fill
            if !is_inside || node.kind == NodeKind::Group || !node.transform.is_upright() =>
        {
            Sizing::Fixed
        }
        sizing => sizing,
    };
    [axis(0), axis(1)]
}

fn has_fixed_track(node: &Node, axis: usize) -> bool {
    let grid = node.auto_layout().and_then(|layout| layout.grid.as_ref());
    let tracks = grid.map(|grid| [&grid.columns, &grid.rows][axis]);
    let mut tracks = tracks.into_iter().flatten();
    tracks.any(|track| matches!(track, Track::Fixed(_)))
}

/// Layouts directly inside of each other are calculated together, because their sizes
/// depend on each other. A turned one is only a box for the layout around it.
fn is_root(document: &Document, id: NodeId) -> bool {
    let is_root = |node: &Node| {
        let is_alone = document.layout_around(node).is_none() || !node.transform.is_upright();
        node.auto_layout().is_some() && is_alone
    };
    document.node(id).is_some_and(is_root)
}

/// What taffy calculates, and which layer each of its nodes stands for.
pub(crate) struct Tree<'a> {
    fonts: &'a Fonts,
    pub taffy: TaffyTree<TextContent>,
    pub nodes: Vec<(NodeId, taffy::NodeId)>,
}

impl<'a> Tree<'a> {
    pub fn new(fonts: &'a Fonts) -> Self {
        Self {
            fonts,
            taffy: TaffyTree::new(),
            nodes: vec![],
        }
    }

    /// Nothing happens for a hidden layer.
    pub fn compute(&mut self, document: &Document, root: NodeId) -> TaffyResult<()> {
        // Fractions are fine, and a rounded text would break too early.
        self.taffy.disable_rounding();
        let Some(top) = self.add(document, root, true)? else {
            return Ok(());
        };
        let space = taffy::Size {
            width: AvailableSpace::MaxContent,
            height: AvailableSpace::MaxContent,
        };
        let fonts = self.fonts;
        self.taffy
            .compute_layout_with_measure(top, space, |input, _, text, style| {
                let size = |known, space| {
                    let text = text.as_ref();
                    text.map_or(taffy::Size::ZERO, |text| measure(fonts, text, known, space))
                };
                let mut output = compute_leaf_layout(input, style, |_, _| 0.0, size);
                // Without a baseline, the bottom of the layer counts.
                if let Some(text) = text {
                    let size = Size::new(output.size.width.into(), output.size.height.into());
                    let layout = fonts.layout(text, size);
                    let first = layout.lines.first().map(|line| line.baseline as f32);
                    output.baselines = Baselines::from_first(first);
                }
                output
            })
    }

    fn calculate(&mut self, document: &Document, root: NodeId) -> TaffyResult<Vec<Op>> {
        self.compute(document, root)?;
        let mut ops = vec![];
        for (id, item) in &self.nodes {
            let place = self.taffy.layout(*item)?;
            let new = Size::new(exact(place.size.width), exact(place.size.height));
            let Some(node) = document.measured(*id) else {
                continue;
            };
            let mut size = node.size;
            let [horizontal, vertical] = match *id == root || node.transform.is_upright() {
                true => sizing(document, &node),
                false => [Sizing::Fixed; 2],
            };
            if horizontal != Sizing::Fixed {
                size.width = new.width;
            }
            if vertical != Sizing::Fixed {
                size.height = new.height;
            }
            if let NodeKind::Text(content) = &node.kind
                && content.sizing == TextSizing::AutoWidth
                && horizontal == Sizing::Fill
            {
                let kind = NodeKind::Text(with_lines(content));
                let prop = Prop::Kind(kind);
                ops.push(Op::Set { node: *id, prop });
            }
            if size != node.size {
                let prop = Prop::Size(size);
                ops.push(Op::Set { node: *id, prop });
            }
            if *id != root {
                let origin = Point::new(exact(place.location.x), exact(place.location.y));
                ops.extend(moved(document, *id, size, origin));
            }
        }
        Ok(ops)
    }

    /// `None` for hidden layers, which take no space.
    fn add(
        &mut self,
        document: &Document,
        id: NodeId,
        is_root: bool,
    ) -> TaffyResult<Option<taffy::NodeId>> {
        let Some(node) = document.measured(id).filter(|node| node.visible) else {
            return Ok(None);
        };
        if !is_root && !node.transform.is_upright() {
            let style = Style {
                size: outer_size(&node),
                ..placed(document, &node)
            };
            let item = self.taffy.new_leaf(style)?;
            self.nodes.push((id, item));
            return Ok(Some(item));
        }
        let mut style = size(document, &node);
        let item = if let Some(layout) = node.auto_layout() {
            arrange(&mut style, layout);
            let mut children = vec![];
            for child in &node.children {
                let is_absolute = document.node(*child).is_some_and(|child| child.absolute);
                if !is_absolute {
                    children.extend(self.add(document, *child, false)?);
                }
            }
            self.taffy.new_with_children(style, &children)?
        } else if let NodeKind::Text(content) = &node.kind {
            self.taffy.new_leaf_with_context(style, content.clone())?
        } else {
            self.taffy.new_leaf(style)?
        };
        self.nodes.push((id, item));
        Ok(Some(item))
    }
}

/// The same text, but it breaks its lines at the width of the layer.
fn with_lines(content: &TextContent) -> TextContent {
    TextContent {
        sizing: TextSizing::AutoHeight,
        ..content.clone()
    }
}

/// The size of a text. taffy asks this several times, first without a width and then with
/// the one that is left. The fonts remember every answer.
fn measure(
    fonts: &Fonts,
    content: &TextContent,
    known: taffy::Size<Option<f32>>,
    space: taffy::Size<AvailableSpace>,
) -> taffy::Size<f32> {
    let on_one_line = || {
        let content = TextContent {
            sizing: TextSizing::AutoWidth,
            ..content.clone()
        };
        fonts.layout(&content, Size::ZERO).size.width.ceil() as f32
    };
    let width = known.width.unwrap_or_else(|| match space.width {
        AvailableSpace::Definite(width) => width,
        AvailableSpace::MaxContent => on_one_line(),
        AvailableSpace::MinContent => 0.0,
    });
    let size = Size::new(width.into(), 0.0);
    let height = fonts.layout(&with_lines(content), size).size.height;
    taffy::Size {
        width,
        height: height as f32,
    }
}

/// The cells of a layer in a grid.
fn placed(document: &Document, node: &Node) -> Style {
    let mut style = Style {
        flex_shrink: 0.0,
        ..Style::default()
    };
    let around = document.layout_around(node);
    if let Some(grid) = around.and_then(|layout| layout.grid.as_ref())
        && let Some(place) = node.grid.map(|place| place.within(grid.columns.len()))
    {
        let cells = |start: u16, count| taffy::Line {
            start: line(start as i16 + 1),
            end: span(count),
        };
        style.grid_column = cells(place.column, place.column_span);
        style.grid_row = cells(place.row, place.row_span);
    }
    style
}

/// How a layer gets its size.
fn size(document: &Document, node: &Node) -> Style {
    let mut style = Style {
        size: to_size(node.size),
        ..placed(document, node)
    };
    let around = document.layout_around(node);
    let is_in_grid = around.is_some_and(|layout| layout.grid.is_some());
    let main_axis = around.map(|layout| match layout.direction {
        Direction::Row => 0,
        Direction::Column => 1,
    });
    for (axis, sizing) in sizing(document, node).into_iter().enumerate() {
        if sizing == Sizing::Fixed {
            continue;
        }
        let Limits { min, max } = node.limits[axis];
        let min = length(min.unwrap_or_default() as f32);
        let max = max.map_or(auto(), |max| length(max as f32));
        if axis == 0 {
            style.size.width = auto();
            style.min_size.width = min;
            style.max_size.width = max;
        } else {
            style.size.height = auto();
            style.min_size.height = min;
            style.max_size.height = max;
        }
        if sizing == Sizing::Fill && is_in_grid && axis == 0 {
            style.justify_self = Some(AlignSelf::STRETCH);
        } else if sizing == Sizing::Fill && !is_in_grid && main_axis == Some(axis) {
            // Starts with nothing, so that all of them get the same.
            style.flex_grow = 1.0;
            style.flex_basis = length(0.0);
        } else if sizing == Sizing::Fill {
            style.align_self = Some(AlignSelf::STRETCH);
        }
    }
    style
}

/// How a frame arranges its children.
fn arrange(style: &mut Style, layout: &AutoLayout) {
    let gap = to_length(match layout.gap {
        Gap::Fixed(gap) => gap,
        Gap::Auto => 0.0,
    });
    let [top, right, bottom, left] = layout.padding.map(to_length);
    let Alignment {
        horizontal,
        vertical,
        baseline,
    } = layout.align;
    style.padding = Rect {
        left,
        right,
        top,
        bottom,
    };
    if let Some(grid) = &layout.grid {
        let align = |align| match align {
            Align::Start => AlignItems::START,
            Align::Center => AlignItems::CENTER,
            Align::End => AlignItems::END,
        };
        style.display = Display::Grid;
        style.justify_items = align(horizontal);
        style.align_items = align(vertical);
        // Hugging rows would become larger otherwise.
        style.align_content = AlignContent::START;
        style.justify_content = JustifyContent::START;
        style.grid_template_columns = grid.columns.iter().map(|track| to_track(*track)).collect();
        style.grid_template_rows = grid.rows.iter().map(|track| to_track(*track)).collect();
        style.gap = taffy::Size {
            width: gap,
            height: to_length(grid.row_gap),
        };
        return;
    }
    let (direction, main, cross) = match layout.direction {
        Direction::Row => (FlexDirection::Row, horizontal, vertical),
        Direction::Column => (FlexDirection::Column, vertical, horizontal),
    };
    style.display = Display::Flex;
    style.flex_direction = direction;
    style.justify_content = match (layout.gap, main) {
        (Gap::Auto, _) => JustifyContent::SPACE_BETWEEN,
        (_, Align::Start) => JustifyContent::START,
        (_, Align::Center) => JustifyContent::CENTER,
        (_, Align::End) => JustifyContent::END,
    };
    style.align_items = match cross {
        _ if baseline && layout.direction == Direction::Row => AlignItems::BASELINE,
        Align::Start => AlignItems::START,
        Align::Center => AlignItems::CENTER,
        Align::End => AlignItems::END,
    };
    style.gap = taffy::Size {
        width: gap,
        height: gap,
    };
    if let (Some(gap), Direction::Row) = (layout.wrap, layout.direction) {
        style.flex_wrap = FlexWrap::Wrap;
        style.gap.height = to_length(gap);
        // The rows stay together, and all of them get the alignment.
        style.align_content = match cross {
            Align::Start => AlignContent::START,
            Align::Center => AlignContent::CENTER,
            Align::End => AlignContent::END,
        };
    }
}

fn to_track(track: Track) -> GridTemplateComponent<String> {
    match track {
        Track::Fixed(size) => length(size as f32),
        // Without the 0, a large child would make its column larger than the others.
        Track::Flexible(share) => minmax(length(0.0), fr(share as f32)),
        Track::Hug => auto(),
    }
}

/// A turned layer needs the space of the box around it.
fn outer_size(node: &Node) -> taffy::Size<taffy::Dimension> {
    let size = node.transform.to_affine(node.size);
    to_size(size.transform_rect_bbox(node.size.to_rect()).size())
}

fn to_size(Size { width, height }: Size) -> taffy::Size<taffy::Dimension> {
    taffy::Size {
        width: length(width as f32),
        height: length(height as f32),
    }
}

/// Moves a layer of this size so that the box around it starts at `origin`.
fn moved(document: &Document, id: NodeId, size: Size, origin: Point) -> Option<Op> {
    let affine = document.measured(id)?.transform.to_affine(size);
    let bounds = affine.transform_rect_bbox(size.to_rect());
    // The box of a group has another transform than the group, but both move together.
    let mut transform = document.node(id)?.transform;
    let position = transform.position + (origin - bounds.origin());
    // Without rounding errors, a second calculation gives exactly the same.
    let round = |value: f64| (value * 1e6).round() / 1e6;
    transform.position = Point::new(round(position.x), round(position.y));
    Some(Op::Set {
        node: id,
        prop: Prop::Transform(transform),
    })
}

fn to_length(value: f64) -> LengthPercentage {
    length(value as f32)
}

/// taffy calculates with about seven digits. Without rounding, 16.1 would come back as
/// 16.100000381.
fn exact(value: f32) -> f64 {
    (f64::from(value) * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Color, Grid, Parent};

    fn frame(document: &mut Document, parent: Parent, direction: Direction) -> NodeId {
        let rect = Rect::new(5.0, 6.0, 205.0, 106.0);
        let mut node = Node::frame(parent, "Frame", rect);
        node.layout = Some(AutoLayout {
            gap: Gap::Fixed(8.0),
            padding: [1.0, 2.0, 3.0, 4.0],
            ..AutoLayout::new(direction)
        });
        document.add_node(node).unwrap()
    }

    fn item(document: &mut Document, parent: NodeId, width: f64, height: f64) -> NodeId {
        let rect = Rect::new(-7.0, 500.0, -7.0 + width, 500.0 + height);
        let node = Node::rectangle(Parent::Node(parent), "Item", rect, Color::hex(0));
        document.add_node(node).unwrap()
    }

    fn text(document: &mut Document, parent: NodeId, size: f64) -> NodeId {
        let mut content = TextContent::new("Text");
        content.size = size;
        let rect = Fonts::new().layout(&content, Size::ZERO).size.to_rect();
        let node = Node::new(Parent::Node(parent), "Text", rect, NodeKind::Text(content));
        document.add_node(node).unwrap()
    }

    fn set(document: &mut Document, node: NodeId, prop: Prop) {
        document.apply(Op::Set { node, prop }).unwrap();
    }

    fn origin(document: &Document, id: NodeId) -> (f64, f64) {
        let node = document.measured(id).unwrap();
        (node.transform.position.x, node.transform.position.y)
    }

    #[test]
    fn rows_and_columns_can_lie_in_each_other() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let row = frame(&mut document, page, Direction::Row);
        let a = item(&mut document, row, 10.5, 20.0);
        let hidden = item(&mut document, row, 50.0, 50.0);
        let visible = Prop::Visible(false);
        document
            .apply(Op::Set {
                node: hidden,
                prop: visible,
            })
            .unwrap();
        let column = frame(&mut document, Parent::Node(row), Direction::Column);
        let b = item(&mut document, column, 30.0, 16.1);
        let c = item(&mut document, column, 30.0, 30.0);

        let result = laid_out(&document, &Fonts::new());
        assert_eq!(origin(&result, row), (5.0, 6.0));
        assert_eq!(origin(&result, a), (4.0, 1.0));
        assert_eq!(origin(&result, column), (22.5, 1.0));
        assert_eq!(origin(&result, b), (4.0, 1.0));
        assert_eq!(origin(&result, c), (4.0, 25.1));
        // A second time changes nothing.
        assert_eq!(laid_out(&result, &Fonts::new()), result);
    }

    #[test]
    fn children_can_lie_at_nine_places() {
        // The frame is 200 x 100. Without the padding, 194 x 96 are left.
        let sides = [Align::Start, Align::Center, Align::End];
        for (direction, second) in [
            (Direction::Row, (28.0, 0.0)),
            (Direction::Column, (0.0, 18.0)),
        ] {
            for (x, horizontal) in sides.into_iter().enumerate() {
                for (y, vertical) in sides.into_iter().enumerate() {
                    let mut document = Document::new();
                    let page = Parent::Page(document.add_page("Page 1"));
                    let id = frame(&mut document, page, direction);
                    let first = item(&mut document, id, 20.0, 10.0);
                    item(&mut document, id, 20.0, 10.0);
                    let mut layout = document.node(id).unwrap().layout.clone().unwrap();
                    layout.align = Alignment {
                        horizontal,
                        vertical,
                        baseline: false,
                    };
                    let prop = Prop::Layout(Some(layout));
                    document.apply(Op::Set { node: id, prop }).unwrap();
                    let free = (174.0 - second.0, 86.0 - second.1);
                    let place = (4.0 + free.0 * x as f64 / 2.0, 1.0 + free.1 * y as f64 / 2.0);
                    let result = laid_out(&document, &Fonts::new());
                    assert_eq!(origin(&result, first), place, "{horizontal:?} {vertical:?}");
                }
            }
        }
    }

    #[test]
    fn a_button_grows_with_its_label() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        // A hugging button in a hugging row, next to something that must move.
        let row = frame(&mut document, page, Direction::Row);
        let button = frame(&mut document, Parent::Node(row), Direction::Row);
        let next = item(&mut document, row, 10.0, 10.0);
        let label = item(&mut document, button, 40.0, 20.0);
        for node in [row, button] {
            let prop = Prop::Sizing([Sizing::Hug; 2]);
            document.apply(Op::Set { node, prop }).unwrap();
        }
        for width in [40.0, 100.0] {
            let prop = Prop::Size(Size::new(width, 20.0));
            document.apply(Op::Set { node: label, prop }).unwrap();
            let result = laid_out(&document, &Fonts::new());
            let size = |id| result.node(id).unwrap().size;
            assert_eq!(size(button), Size::new(width + 6.0, 24.0));
            assert_eq!(size(row), Size::new(width + 30.0, 28.0));
            assert_eq!(origin(&result, next), (width + 18.0, 1.0));
        }
        // Without content, only the padding is left.
        for node in [button, next] {
            document.apply(Op::Remove { node }).unwrap();
        }
        let result = laid_out(&document, &Fonts::new());
        assert_eq!(result.node(row).unwrap().size, Size::new(6.0, 4.0));
    }

    #[test]
    fn filling_layers_share_the_space() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        // Inside of the padding, 194 x 96 are left.
        let row = frame(&mut document, page, Direction::Row);
        let fixed = item(&mut document, row, 28.0, 10.0);
        let a = item(&mut document, row, 1.0, 10.0);
        let b = item(&mut document, row, 500.0, 10.0);
        let set = |document: &mut Document, node, prop| {
            document.apply(Op::Set { node, prop }).unwrap();
        };
        for node in [a, b] {
            set(&mut document, node, Prop::Sizing([Sizing::Fill; 2]));
        }
        let widths = |document: &Document| {
            let result = laid_out(document, &Fonts::new());
            assert_eq!(result.node(b).unwrap().size.height, 96.0);
            [row, fixed, a, b].map(|id| result.node(id).unwrap().size.width)
        };
        assert_eq!(widths(&document), [200.0, 28.0, 75.0, 75.0]);
        let limits = |min, max| Prop::Limits([Limits { min, max }, Limits::default()]);
        set(&mut document, a, limits(None, Some(30.0)));
        assert_eq!(widths(&document), [200.0, 28.0, 30.0, 120.0]);
        set(&mut document, a, limits(Some(100.0), None));
        assert_eq!(widths(&document), [200.0, 28.0, 100.0, 50.0]);
        // Without anything that has a size, a hugging frame keeps its own.
        set(
            &mut document,
            row,
            Prop::Sizing([Sizing::Hug, Sizing::Fixed]),
        );
        set(&mut document, a, limits(None, None));
        set(&mut document, fixed, Prop::Visible(false));
        assert_eq!(widths(&document), [200.0, 28.0, 93.0, 93.0]);
    }

    #[test]
    fn a_text_breaks_its_lines_where_the_space_ends() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        // A card with a fixed width, and a row in it with an icon and a text.
        let card = frame(&mut document, page, Direction::Column);
        let row = frame(&mut document, Parent::Node(card), Direction::Row);
        item(&mut document, row, 40.0, 20.0);
        let label = text(&mut document, row, 16.0);
        let line = document.node(label).unwrap().size.height;
        let mut set = |node, prop| _ = document.apply(Op::Set { node, prop }).unwrap();
        let long = TextContent::new("One text that does not fit in here");
        set(label, Prop::Kind(NodeKind::Text(long)));
        set(label, Prop::Sizing([Sizing::Fill, Sizing::Fixed]));
        set(row, Prop::Sizing([Sizing::Fill, Sizing::Hug]));
        set(card, Prop::Sizing([Sizing::Fixed, Sizing::Hug]));
        let result = laid_out(&document, &Fonts::new());
        let size = |id| result.node(id).unwrap().size;
        // 200 without three paddings and gaps.
        assert_eq!(size(label).width, 140.0);
        let lines = (size(label).height / line).round();
        assert!(lines > 1.0, "{lines}");
        assert!((size(label).height - lines * line).abs() < 0.1);
        assert!((size(row).height - size(label).height - 4.0).abs() < 0.01);
        assert!((size(card).height - size(row).height - 4.0).abs() < 0.01);
        let NodeKind::Text(content) = &result.node(label).unwrap().kind else {
            panic!("no text");
        };
        assert_eq!(content.sizing, TextSizing::AutoHeight);
    }

    #[test]
    fn a_grid_shares_the_space_between_its_columns() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let grid = frame(&mut document, page, Direction::Row);
        let mut layout = document.node(grid).unwrap().layout.clone().unwrap();
        // 200 - 2 - 4 of padding - 2 * 8 of gaps - 58 = 120 are left for the shares.
        layout.grid = Some(Grid {
            columns: vec![
                Track::Fixed(58.0),
                Track::Flexible(1.0),
                Track::Flexible(2.0),
            ],
            rows: vec![Track::Hug],
            row_gap: 5.0,
        });
        set(&mut document, grid, Prop::Layout(Some(layout.clone())));
        let a = item(&mut document, grid, 10.0, 20.0);
        let wide = item(&mut document, grid, 90.0, 30.0);
        let filling = item(&mut document, grid, 10.0, 10.0);
        let below = item(&mut document, grid, 10.0, 10.0);
        set(&mut document, filling, Prop::Sizing([Sizing::Fill; 2]));
        let result = laid_out(&document, &Fonts::new());
        assert_eq!(origin(&result, a), (4.0, 1.0));
        // Its column is only 40 wide.
        assert_eq!(origin(&result, wide), (70.0, 1.0));
        assert_eq!(origin(&result, filling), (118.0, 1.0));
        assert_eq!(result.node(filling).unwrap().size, Size::new(80.0, 30.0));
        // The grid has created another row.
        assert_eq!(origin(&result, below), (4.0, 36.0));

        layout.align.horizontal = Align::End;
        layout.grid = Some(Grid {
            columns: vec![Track::Hug, Track::Fixed(100.0)],
            rows: vec![Track::Fixed(50.0), Track::Fixed(40.0)],
            row_gap: 5.0,
        });
        set(&mut document, grid, Prop::Layout(Some(layout)));
        set(&mut document, grid, Prop::Sizing([Sizing::Hug; 2]));
        let result = laid_out(&document, &Fonts::new());
        // 4 + 10 + 8 + 100 + 2 and 1 + 50 + 5 + 40 + 3
        assert_eq!(result.node(grid).unwrap().size, Size::new(124.0, 99.0));
        assert_eq!(origin(&result, wide), (32.0, 1.0));
        assert_eq!(origin(&result, below), (112.0, 56.0));
    }

    #[test]
    fn a_row_continues_below_and_ignores_absolute_layers() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        // Without the padding, it is 194 wide.
        let row = frame(&mut document, page, Direction::Row);
        let items = [90.0, 90.0, 90.0].map(|width| item(&mut document, row, width, 20.0));
        let badge = frame(&mut document, Parent::Node(row), Direction::Row);
        let label = item(&mut document, badge, 500.0, 500.0);
        let mut layout = document.node(row).unwrap().layout.clone().unwrap();
        layout.wrap = Some(5.0);
        let set = |node, prop| Op::Set { node, prop };
        for op in [
            set(row, Prop::Layout(Some(layout))),
            set(row, Prop::Sizing([Sizing::Fixed, Sizing::Hug])),
            set(badge, Prop::Absolute(true)),
        ] {
            document.apply(op).unwrap();
        }
        let result = laid_out(&document, &Fonts::new());
        let places = items.map(|id| origin(&result, id));
        assert_eq!(places, [(4.0, 1.0), (102.0, 1.0), (4.0, 26.0)]);
        assert_eq!(result.node(row).unwrap().size, Size::new(200.0, 49.0));
        assert_eq!(origin(&result, badge), (5.0, 6.0));
        // It still arranges its own content.
        assert_eq!(origin(&result, label), (4.0, 1.0));
    }

    #[test]
    fn an_automatic_gap_spreads_the_children() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let row = frame(&mut document, page, Direction::Row);
        let prop = Prop::Layout(Some(AutoLayout {
            gap: Gap::Auto,
            ..AutoLayout::new(Direction::Row)
        }));
        document.apply(Op::Set { node: row, prop }).unwrap();
        let first = item(&mut document, row, 20.0, 10.0);
        let result = laid_out(&document, &Fonts::new());
        assert_eq!(origin(&result, first), (0.0, 0.0));
        let second = item(&mut document, row, 20.0, 10.0);
        let third = item(&mut document, row, 40.0, 10.0);
        let result = laid_out(&document, &Fonts::new());
        assert_eq!(origin(&result, second), (80.0, 0.0));
        assert_eq!(origin(&result, third), (160.0, 0.0));
    }

    #[test]
    fn texts_of_different_sizes_stand_on_one_line() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let row = frame(&mut document, page, Direction::Row);
        let mut layout = AutoLayout::new(Direction::Row);
        layout.align.baseline = true;
        let prop = Prop::Layout(Some(layout.clone()));
        document.apply(Op::Set { node: row, prop }).unwrap();
        let fonts = Fonts::new();
        let texts = [12.0, 40.0].map(|size| text(&mut document, row, size));
        // A text inside of a button counts too, and an icon stands on the line.
        let button = frame(&mut document, Parent::Node(row), Direction::Row);
        let mut layout = document.node(button).unwrap().layout.clone().unwrap();
        layout.align.vertical = Align::Center;
        let prop = Prop::Layout(Some(layout));
        document.apply(Op::Set { node: button, prop }).unwrap();
        let label = text(&mut document, button, 16.0);
        let icon = item(&mut document, row, 10.0, 10.0);

        let result = laid_out(&document, &fonts);
        let baseline = |id| {
            let node = result.node(id).unwrap();
            let top = result.to_page(node.parent) * node.transform.position;
            let bottom = match &node.kind {
                NodeKind::Text(content) => fonts.layout(content, node.size).lines[0].baseline,
                _ => node.size.height,
            };
            top.y + bottom
        };
        let expected = baseline(texts[1]);
        for id in [texts[0], label, icon] {
            assert!((baseline(id) - expected).abs() < 0.01, "{id:?}");
        }
    }

    #[test]
    fn groups_and_turned_layers_take_the_space_of_their_box() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let row = frame(&mut document, page, Direction::Row);
        let turned = item(&mut document, row, 10.0, 40.0);
        let mut transform = document.node(turned).unwrap().transform;
        transform.rotation = 90.0;
        let prop = Prop::Transform(transform);
        document.apply(Op::Set { node: turned, prop }).unwrap();
        let rect = Rect::ZERO;
        let group = Node::new(Parent::Node(row), "Group", rect, NodeKind::Group);
        let group = document.add_node(group).unwrap();
        let inside = item(&mut document, group, 30.0, 10.0);

        let result = laid_out(&document, &Fonts::new());
        let place = |id| {
            let node = result.node(id).unwrap();
            let affine = result.to_page(node.parent) * node.transform.to_affine(node.size);
            affine.transform_rect_bbox(node.size.to_rect())
        };
        // On the page, so the place of the frame comes on top.
        let near = |a: Rect, b: Rect| (a.origin() - b.origin()).hypot() < 1e-3;
        assert!(near(place(turned), Rect::new(9.0, 7.0, 49.0, 17.0)));
        assert!(near(place(inside), Rect::new(57.0, 7.0, 87.0, 17.0)));
    }

    #[test]
    fn a_turned_frame_still_hugs_its_content() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let row = frame(&mut document, page, Direction::Row);
        let turned = frame(&mut document, Parent::Node(row), Direction::Row);
        item(&mut document, turned, 94.0, 26.0);
        let next = item(&mut document, row, 10.0, 10.0);
        let hugging = Prop::Sizing([Sizing::Hug; 2]);
        set(&mut document, turned, hugging);
        let transform = document.node(turned).unwrap().transform;
        let transform = Prop::Transform(transform.with_rotation(90.0));
        set(&mut document, turned, transform);

        let result = laid_out(&document, &Fonts::new());
        let node = result.node(turned).unwrap();
        // 6 for the padding on both sides, and 4 above and below.
        assert_eq!(node.size, Size::new(100.0, 30.0));
        assert_eq!(node.transform.corner(node.size), (34.0, 1.0).into());
        assert_eq!(origin(&result, next), (42.0, 1.0));
    }

    #[test]
    fn the_deepest_nesting_fits_on_the_stack() {
        let mut document = Document::new();
        let mut parent = Parent::Page(document.add_page("Page 1"));
        for _ in 0..100 {
            parent = Parent::Node(frame(&mut document, parent, Direction::Row));
        }
        // The threads of tests have 2 MB, like the one that exports.
        assert_eq!(laid_out(&document, &Fonts::new()).pages().len(), 1);
    }
}
