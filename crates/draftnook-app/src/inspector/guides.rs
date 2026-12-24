//! The list of layout guides of a frame.

use std::cell::RefCell;

use draftnook_doc::{
    GuideKind, GuideTracks, LayoutGuide, MAX_GUIDE_TRACKS, MAX_LENGTH, Node, Prop, StyleKind,
};
use draftnook_editor::{Edit, Layers};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{dropdown, pair, section};
use eframe::egui::{Ui, vec2};

use super::auto_layout::optional_number;
use super::list::{change_lists, list};
use super::paints::{Look, eye};
use super::{Number, styles};

pub fn show(ui: &mut Ui, look: &mut Look, layers: &Layers) -> Option<Edit> {
    if !layers.all(Node::is_frame) {
        return None;
    }
    let kind = StyleKind::Guides;
    let theme = look.theme;
    if styles::common(layers, kind).is_some() {
        let show = |ui: &mut Ui| styles::current(ui, look, layers, kind);
        return section(ui, theme, "Layout guide", None, show).1.flatten();
    }
    let shown = layers.common(|node| node.guides.clone());
    let look = RefCell::new(look);
    let (mut numbers, mut chosen) = (None, None);
    let button = |ui: &mut Ui| {
        chosen = styles::open_button(ui, &mut look.borrow_mut(), layers, kind);
    };
    let entry = |ui: &mut Ui, guide: &LayoutGuide, index| {
        let edit = kind_and_eye(ui, &look.borrow(), guide);
        let guides = Guides {
            look: &look.borrow(),
            layers,
            index,
        };
        numbers = numbers.take().or(guides.numbers(ui, guide.kind));
        edit
    };
    let title = "Layout guide";
    let result = list(ui, theme, title, shown.as_deref(), button, entry);
    let Some(result) = result else {
        return numbers.or(chosen);
    };
    let (is_same, new) = (shown.is_some(), LayoutGuide::NEW);
    Some(change_lists(
        layers,
        result,
        is_same,
        |node| &node.guides,
        new,
        Prop::Guides,
    ))
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Columns,
    Rows,
    Grid,
}

fn kind_and_eye(ui: &mut Ui, look: &Look, guide: &LayoutGuide) -> Option<(LayoutGuide, bool)> {
    let width = ui.available_width() - height::CONTROL - space::XS;
    let row = ui.horizontal(|ui| {
        let options = [
            (Kind::Columns, "Columns"),
            (Kind::Rows, "Rows"),
            (Kind::Grid, "Grid"),
        ];
        let mut new = *guide;
        let (old, tracks) = match guide.kind {
            GuideKind::Columns(tracks) => (Kind::Columns, Some(tracks)),
            GuideKind::Rows(tracks) => (Kind::Rows, Some(tracks)),
            GuideKind::Grid(_) => (Kind::Grid, None),
        };
        let mut kind = Some(old);
        ui.allocate_ui(vec2(width, height::CONTROL), |ui| {
            dropdown(ui, look.theme, "Kind", &mut kind, &options);
        });
        if let Some(kind) = kind.filter(|kind| *kind != old) {
            let tracks = tracks.unwrap_or(GuideTracks::NEW);
            new.kind = match kind {
                Kind::Columns => GuideKind::Columns(tracks),
                Kind::Rows => GuideKind::Rows(tracks),
                Kind::Grid => GuideKind::Grid(8.0),
            };
        }
        new.visible = eye(ui, look.theme, guide.visible) != guide.visible;
        (new != *guide).then_some((new, true))
    });
    row.inner
}

struct Guides<'a> {
    look: &'a Look<'a>,
    layers: &'a Layers<'a>,
    index: usize,
}

impl Guides<'_> {
    fn numbers(&self, ui: &mut Ui, kind: GuideKind) -> Option<Edit> {
        if let GuideKind::Grid(_) = kind {
            let size = |kind: &mut GuideKind| match kind {
                GuideKind::Grid(size) => *size,
                _ => 0.0,
            };
            return self.number(ui, "Size", 1.0..=MAX_LENGTH, size, |kind, size| {
                *kind = GuideKind::Grid(size);
            });
        }
        let length = 0.0..=MAX_LENGTH;
        let count = 1.0..=f64::from(MAX_GUIDE_TRACKS);
        let (count, width) = pair(
            ui,
            |ui| {
                let get = |tracks: &GuideTracks| f64::from(tracks.count);
                self.track(ui, "Count", count, get, |tracks, count| {
                    tracks.count = count.round() as u16;
                })
            },
            |ui| {
                let name = match kind {
                    GuideKind::Rows(_) => "Height",
                    _ => "Width",
                };
                self.width(ui, name)
            },
        );
        let (margin, gap) = pair(
            ui,
            |ui| {
                let get = |tracks: &GuideTracks| tracks.margin;
                self.track(ui, "Margin", length.clone(), get, |tracks, margin| {
                    tracks.margin = margin;
                })
            },
            |ui| {
                let get = |tracks: &GuideTracks| tracks.gap;
                self.track(ui, "Gap", length.clone(), get, |tracks, gap| {
                    tracks.gap = gap;
                })
            },
        );
        count.or(width).or(margin).or(gap)
    }

    fn width(&self, ui: &mut Ui, name: &str) -> Option<Edit> {
        let shown = self.layers.common(|node| {
            let tracks = self
                .kind(node)
                .and_then(|mut kind| tracks(&mut kind).copied());
            tracks.and_then(|tracks| tracks.width)
        });
        let width = optional_number(ui, self.look.theme, name, shown)?;
        // A column without any width would not be visible.
        let width = width.filter(|width| *width > 0.0);
        let ops = self.layers.change(|node| {
            self.changed(node, |kind| {
                if let Some(tracks) = tracks(kind) {
                    tracks.width = width;
                }
            })
        });
        Some(Edit::finished(ops))
    }

    fn track(
        &self,
        ui: &mut Ui,
        label: &str,
        range: std::ops::RangeInclusive<f64>,
        get: impl Fn(&GuideTracks) -> f64,
        set: impl Fn(&mut GuideTracks, f64),
    ) -> Option<Edit> {
        let get = |kind: &mut GuideKind| tracks(kind).map_or(0.0, |tracks| get(tracks));
        self.number(ui, label, range, get, |kind, value| {
            if let Some(tracks) = tracks(kind) {
                set(tracks, value);
            }
        })
    }

    fn number(
        &self,
        ui: &mut Ui,
        label: &str,
        range: std::ops::RangeInclusive<f64>,
        get: impl Fn(&mut GuideKind) -> f64,
        set: impl Fn(&mut GuideKind, f64),
    ) -> Option<Edit> {
        let number = Number {
            label,
            range,
            unit: "",
        };
        let get = |node: &Node| self.kind(node).map_or(0.0, |mut kind| get(&mut kind));
        number.show(ui, self.look.theme, self.layers, get, |node, value| {
            self.changed(node, |kind| set(kind, value))
        })
    }

    fn kind(&self, node: &Node) -> Option<GuideKind> {
        node.guides.get(self.index).map(|guide| guide.kind)
    }

    fn changed(&self, node: &Node, change: impl Fn(&mut GuideKind)) -> Vec<Prop> {
        let mut guides = node.guides.clone();
        if let Some(guide) = guides.get_mut(self.index) {
            change(&mut guide.kind);
        }
        vec![Prop::Guides(guides)]
    }
}

fn tracks(kind: &mut GuideKind) -> Option<&mut GuideTracks> {
    match kind {
        GuideKind::Columns(tracks) | GuideKind::Rows(tracks) => Some(tracks),
        GuideKind::Grid(_) => None,
    }
}
