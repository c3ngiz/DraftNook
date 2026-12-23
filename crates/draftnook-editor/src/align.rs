//! Lining up layers. Everything goes by the outer bounds on the page, so rotated layers
//! line up the way they look.

use draftnook_doc::kurbo::{Point, Rect, Vec2};
use draftnook_doc::{NodeId, Op, Parent};

use crate::{Command, Editor};

/// The part of the smaller height that two layers must share to be in the same row.
const ROW_OVERLAP: f64 = 0.5;

impl Editor {
    /// What layers are aligned to: a single one to its parent, and several to the box
    /// around them.
    fn align_target(&self) -> Option<Rect> {
        if let [id] = self.selection[..] {
            let node = self.document.node(id)?;
            let Parent::Node(parent) = node.parent else {
                return None;
            };
            if self.document.layout_around(node).is_some() {
                return None;
            }
            return Some(self.scene().item(parent)?.bounds());
        }
        let bounds = self.layer_bounds().into_iter().map(|(_, bounds)| bounds);
        bounds.reduce(|all, layer| all.union(layer))
    }

    pub(crate) fn can_align(&self) -> bool {
        self.align_target().is_some()
    }

    fn layer_bounds(&self) -> Vec<(NodeId, Rect)> {
        // An auto layout decides about its own layers.
        let is_free = |id: &NodeId| {
            let node = self.document.node(*id);
            node.is_some_and(|node| self.document.layout_around(node).is_none())
        };
        let ids = self.top_selection().into_iter().filter(is_free);
        let bounds = ids.filter_map(|id| Some((id, self.scene().item(id)?.bounds())));
        bounds.collect()
    }

    pub(crate) fn align(&mut self, command: Command) {
        let Some(target) = self.align_target() else {
            return;
        };
        let places = self.layer_bounds().into_iter().map(|(id, layer)| {
            let distance = match command {
                Command::AlignLeft => Vec2::new(target.x0 - layer.x0, 0.0),
                Command::AlignRight => Vec2::new(target.x1 - layer.x1, 0.0),
                Command::AlignTop => Vec2::new(0.0, target.y0 - layer.y0),
                Command::AlignBottom => Vec2::new(0.0, target.y1 - layer.y1),
                Command::AlignCenters => Vec2::new(target.center().x - layer.center().x, 0.0),
                _ => Vec2::new(0.0, target.center().y - layer.center().y),
            };
            (id, layer.origin() + distance)
        });
        self.move_to(places.collect());
    }

    /// Makes the gaps between layers equal. The outer two stay where they are.
    pub(crate) fn distribute(&mut self, horizontal: bool) {
        let mut layers = self.layer_bounds();
        let side = |rect: Rect| match horizontal {
            true => (rect.x0, rect.x1),
            false => (rect.y0, rect.y1),
        };
        layers.sort_by(|a, b| side(a.1).0.total_cmp(&side(b.1).0));
        let Some(start) = layers.first().map(|(_, first)| side(*first).0) else {
            return;
        };
        let end = layers.iter().map(|(_, layer)| side(*layer).1);
        let end = end.fold(start, f64::max);
        let used: f64 = layers.iter().map(|(_, layer)| length(side(*layer))).sum();
        let gap = (end - start - used) / (layers.len().max(2) - 1) as f64;
        let mut next = start;
        let places = layers.into_iter().map(|(id, layer)| {
            let place = match horizontal {
                true => Point::new(next, layer.y0),
                false => Point::new(layer.x0, next),
            };
            next += length(side(layer)) + gap;
            (id, place)
        });
        self.move_to(places.collect());
    }

    /// Puts layers that lie roughly in a row, a column or a grid into an exact one.
    pub(crate) fn tidy_up(&mut self) {
        let rows = rows(self.layer_bounds());
        let bounds = rows.iter().flatten().map(|(_, layer)| *layer);
        let Some(bounds) = bounds.reduce(|all, layer| all.union(layer)) else {
            return;
        };
        let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);
        let column_widths: Vec<_> = (0..column_count)
            .map(|column| {
                largest(
                    rows.iter()
                        .filter_map(|row| Some(row.get(column)?.1.width())),
                )
            })
            .collect();
        let next_to = rows.iter().flat_map(|row| row.windows(2));
        let column_gap = average_gap(next_to.map(|pair| pair[1].1.x0 - pair[0].1.x1));
        let below = rows.windows(2).map(|pair| {
            let bottom = largest(pair[0].iter().map(|(_, layer)| layer.y1));
            let tops = pair[1].iter().map(|(_, layer)| layer.y0);
            tops.fold(f64::INFINITY, f64::min) - bottom
        });
        let row_gap = average_gap(below);

        let mut places = vec![];
        let mut y = bounds.y0;
        for row in &rows {
            let mut x = bounds.x0;
            for ((id, _), width) in row.iter().zip(&column_widths) {
                places.push((*id, Point::new(x, y)));
                x += width + column_gap;
            }
            y += largest(row.iter().map(|(_, layer)| layer.height())) + row_gap;
        }
        self.move_to(places);
    }

    /// Moves the top left corner of each layer to a point of the page.
    fn move_to(&mut self, places: Vec<(NodeId, Point)>) {
        let ops = places.into_iter().flat_map(|(id, place)| -> Vec<Op> {
            let Some(item) = self.scene().item(id) else {
                return vec![];
            };
            self.move_layers_by(&[id], place - item.bounds().origin())
        });
        self.commit(ops.collect());
    }
}

fn length((from, to): (f64, f64)) -> f64 {
    to - from
}

fn largest(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(f64::NEG_INFINITY, f64::max)
}

/// A whole number, and never negative, so that layers no longer overlap.
fn average_gap(gaps: impl Iterator<Item = f64>) -> f64 {
    let gaps: Vec<_> = gaps.collect();
    let sum: f64 = gaps.iter().sum();
    (sum / gaps.len().max(1) as f64).round().max(0.0)
}

/// Layers from top to bottom, and from left to right in every row.
fn rows(mut layers: Vec<(NodeId, Rect)>) -> Vec<Vec<(NodeId, Rect)>> {
    layers.sort_by(|a, b| a.1.center().y.total_cmp(&b.1.center().y));
    let mut rows: Vec<Vec<(NodeId, Rect)>> = vec![];
    for layer in layers {
        let is_beside = |other: &(NodeId, Rect)| {
            let shared = layer.1.y1.min(other.1.y1) - layer.1.y0.max(other.1.y0);
            shared >= ROW_OVERLAP * layer.1.height().min(other.1.height())
        };
        match rows.last_mut() {
            Some(row) if row.first().is_some_and(is_beside) => row.push(layer),
            _ => rows.push(vec![layer]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.1.x0.total_cmp(&b.1.x0));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Color, Document, Node};

    /// Layers directly on the page, all of them selected. The last one is rotated by 90
    /// degrees, but these are the bounds as they look.
    fn editor(rects: &[Rect]) -> Editor {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let ids = rects.iter().enumerate().map(|(index, rect)| {
            let mut node = Node::rectangle(page, "Rectangle", *rect, Color::hex(0));
            if index == rects.len() - 1 {
                let size = draftnook_doc::kurbo::Size::new(rect.height(), rect.width());
                node.transform = draftnook_doc::Transform {
                    rotation: 90.0,
                    ..draftnook_doc::Transform::at(rect.center() - size.to_vec2() / 2.0)
                };
                node.size = size;
            }
            document.add_node(node).unwrap()
        });
        let selection = ids.collect();
        let mut editor = Editor::new(document);
        editor.selection = selection;
        editor
    }

    fn bounds(editor: &Editor) -> Vec<Rect> {
        let round = |value: f64| (value * 1e6).round() / 1e6;
        let layers = editor.layer_bounds().into_iter();
        let layers =
            layers.map(|(_, r)| Rect::new(round(r.x0), round(r.y0), round(r.x1), round(r.y1)));
        layers.collect()
    }

    const LAYERS: [Rect; 3] = [
        Rect::new(0.0, 0.0, 100.0, 50.0),
        Rect::new(300.0, 10.0, 340.0, 30.0),
        Rect::new(120.0, 100.0, 140.0, 200.0),
    ];

    #[test]
    fn different_sizes_and_rotated_layers_line_up() {
        for (command, expected) in [
            (Command::AlignLeft, [0.0, 0.0, 0.0]),
            (Command::AlignCenters, [120.0, 150.0, 160.0]),
            (Command::AlignRight, [240.0, 300.0, 320.0]),
        ] {
            let mut editor = editor(&LAYERS);
            editor.run(command);
            let after = bounds(&editor);
            assert_eq!(
                after.iter().map(|rect| rect.x0).collect::<Vec<_>>(),
                expected
            );
            assert_eq!(after[2].y0, 100.0);
        }
        for (command, expected) in [
            (Command::AlignTop, [0.0, 0.0, 0.0]),
            (Command::AlignMiddles, [75.0, 90.0, 50.0]),
            (Command::AlignBottom, [150.0, 180.0, 100.0]),
        ] {
            let mut editor = editor(&LAYERS);
            editor.run(command);
            let after = bounds(&editor);
            assert_eq!(
                after.iter().map(|rect| rect.y0).collect::<Vec<_>>(),
                expected
            );
        }
    }

    #[test]
    fn a_single_layer_aligns_to_its_parent() {
        let mut editor = editor(&LAYERS[..2]);
        let ids = editor.selection.clone();
        editor.select(ids[1]);
        assert!(!editor.is_enabled(Command::AlignRight));
        editor.move_layers(&[ids[1]], Parent::Node(ids[0]), 0);
        editor.run(Command::AlignRight);
        assert_eq!(bounds(&editor)[0].x1, 100.0);
    }

    #[test]
    fn distributing_makes_equal_gaps() {
        let mut editor = editor(&LAYERS);
        editor.run(Command::DistributeHorizontally);
        // 340 wide, of which the layers take 160.
        let after = bounds(&editor);
        assert_eq!((after[0].x0, after[2].x0, after[1].x0), (0.0, 190.0, 300.0));
        editor.toggle(editor.selection[0]);
        assert!(!editor.is_enabled(Command::DistributeHorizontally));
    }

    #[test]
    fn a_rough_grid_becomes_exact() {
        let cell = |x, y| Rect::new(x, y, x + 50.0, y + 40.0);
        let mut editor = editor(&[
            cell(63.0, 4.0),
            cell(0.0, 0.0),
            cell(5.0, 58.0),
            cell(80.0, 50.0),
        ]);
        editor.run(Command::TidyUp);
        // The gaps were 13 and 25 to the side, and 6 downwards.
        assert_eq!(
            bounds(&editor),
            [
                cell(69.0, 0.0),
                cell(0.0, 0.0),
                cell(0.0, 46.0),
                cell(69.0, 46.0)
            ]
        );
    }
}
