//! The window that plays a prototype.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use draftnook_doc::NodeId;
use draftnook_doc::kurbo::{self, Affine};
use draftnook_editor::{Editor, Player, PlayerEvent, Reaction, Shown};
use draftnook_scene::Scene;
use draftnook_text::Fonts;
use draftnook_ui::tokens::{self, Theme, height, space};
use draftnook_ui::{ButtonKind, button, dropdown, segmented_control};
use eframe::egui::emath::GuiRounding;
use eframe::egui::{
    CentralPanel, Color32, Context, CornerRadius, Event, Frame, Id, Key, Margin, OpenUrl, Panel,
    PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
    ViewportBuilder, ViewportId, vec2,
};

use crate::previews::{WHOLE, image};
use crate::shortcuts;

/// How wide the edge of the device is, in points.
const DEVICE_EDGE: f32 = 12.0;
/// How long the hotspots light up, in seconds.
const HINT_TIME: f64 = 0.6;
/// How many pictures stay in memory.
const PICTURES: usize = 8;

/// Both windows use it, but never at the same time.
pub struct Present(Arc<Mutex<Stage>>);

struct Stage {
    theme: Theme,
    title: String,
    fonts: Arc<Fonts>,
    /// `None` if the page has no starting point.
    player: Option<Player>,
    /// Where the page can start.
    flows: Vec<(NodeId, String)>,
    start: Option<NodeId>,
    /// Whether the prototype is as large as the window allows. Otherwise, it has its real size.
    fits: bool,
    pictures: Vec<Picture>,
    /// When a click was beside everything that can be clicked.
    missed: Option<f64>,
    /// The address that the prototype wants to open.
    link: Option<String>,
    /// When the last frame was drawn, in seconds.
    last: Option<f64>,
    wants_restart: bool,
    is_closed: bool,
}

struct Picture {
    scene: Arc<Scene>,
    view: Affine,
    size: [u32; 2],
    texture: TextureHandle,
}

impl Present {
    pub fn new(theme: Theme, editor: &Editor, fonts: Arc<Fonts>, title: String) -> Self {
        let mut stage = Stage {
            theme,
            title,
            fonts,
            player: None,
            flows: vec![],
            // A selected screen says where to start, if a flow starts there.
            start: editor.selection().first().copied(),
            fits: true,
            pictures: vec![],
            missed: None,
            link: None,
            last: None,
            wants_restart: false,
            is_closed: false,
        };
        stage.restart(editor);
        Self(Arc::new(Mutex::new(stage)))
    }

    /// Call this in every frame of the main window. Returns false once the window is closed.
    pub fn show(&self, ctx: &Context, theme: &Theme, editor: &Editor) -> bool {
        let id = ViewportId::from_hash_of("present");
        let title = {
            let mut stage = lock(&self.0);
            if stage.is_closed {
                return false;
            }
            if std::mem::take(&mut stage.wants_restart) {
                stage.restart(editor);
            }
            if stage.theme != *theme {
                stage.theme = theme.clone();
                ctx.request_repaint_of(id);
            }
            stage.title.clone()
        };
        let builder = ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([560.0, 900.0])
            .with_min_inner_size([360.0, 360.0]);
        let stage = Arc::clone(&self.0);
        // This window draws itself, so an animation in it does not redraw the editor.
        ctx.show_viewport_deferred(id, builder, move |ui, _| {
            let mut stage = lock(&stage);
            stage.show(ui);
            if stage.is_closed || stage.wants_restart {
                ui.ctx().request_repaint_of(ViewportId::ROOT);
            }
        });
        true
    }
}

/// After a panic in one window, the other one can still go on.
fn lock(stage: &Mutex<Stage>) -> std::sync::MutexGuard<'_, Stage> {
    stage.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Stage {
    /// Starts again, with the design as it is now.
    fn restart(&mut self, editor: &Editor) {
        let document = editor.document();
        let screens = document.screens(editor.page());
        let flows = document
            .page(editor.page())
            .map_or(&[][..], |page| &page.flows);
        let flows = flows.iter().filter(|flow| screens.contains(&flow.start));
        self.flows = flows.map(|flow| (flow.start, flow.name.clone())).collect();
        let is_flow = |start: &NodeId| self.flows.iter().any(|(flow, _)| flow == start);
        let first = self.flows.first().map(|(start, _)| *start);
        self.start = self.start.filter(is_flow).or(first);
        let fonts = Arc::clone(&self.fonts);
        self.player = self
            .start
            .and_then(|start| Player::new(editor.source().clone(), editor.page(), start, fonts));
        self.pictures.clear();
        self.missed = None;
        self.link = None;
        self.last = None;
    }

    fn show(&mut self, ui: &mut Ui) {
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        if escape || ui.input(|input| input.viewport().close_requested()) {
            self.is_closed = true;
        }
        let theme = self.theme.clone();
        let bar = Frame::new()
            .fill(theme.surface_panel)
            .inner_margin(Margin::same(space::S as i8));
        Panel::top("present_bar")
            .frame(bar)
            .show(ui, |ui| self.bar(ui, &theme));
        let area = Frame::new()
            .fill(theme.surface_app)
            .inner_margin(Margin::same(space::L as i8));
        if let Some(link) = self.link.clone() {
            Panel::bottom("present_link")
                .frame(bar)
                .show(ui, |ui| self.ask(ui, &theme, &link));
        }
        CentralPanel::no_frame().frame(area).show(ui, |ui| {
            if self.player.is_some() {
                self.stage(ui, &theme);
            } else {
                ui.centered_and_justified(|ui| {
                    ui.weak("Add a starting point to play this page");
                });
            }
        });
    }

    /// The design can come from anywhere, so it cannot open a web page on its own.
    fn ask(&mut self, ui: &mut Ui, theme: &Theme, link: &str) {
        ui.label("This prototype wants to open:");
        ui.label(link);
        ui.horizontal(|ui| {
            let open = button(ui, theme, "Open in browser", ButtonKind::Primary).clicked();
            if open {
                ui.ctx().open_url(OpenUrl::new_tab(link));
            }
            if button(ui, theme, "Cancel", ButtonKind::Secondary).clicked() || open {
                self.link = None;
            }
        });
    }

    fn bar(&mut self, ui: &mut Ui, theme: &Theme) {
        ui.horizontal(|ui| {
            if self.flows.len() > 1 {
                let flows = self.flows.iter();
                let options: Vec<_> = flows.map(|(start, name)| (*start, name.as_str())).collect();
                ui.allocate_ui(vec2(160.0, height::CONTROL), |ui| {
                    if dropdown(ui, theme, "Flow", &mut self.start, &options) {
                        self.wants_restart = true;
                    }
                });
            }
            let mut fits = Some(self.fits);
            let options = [(true, "Fit"), (false, "100%")];
            if segmented_control(ui, theme, &mut fits, &options) {
                self.fits = fits.unwrap_or(true);
            }
            if button(ui, theme, "Restart", ButtonKind::Secondary).clicked() {
                self.wants_restart = true;
            }
        });
    }

    fn stage(&mut self, ui: &mut Ui, theme: &Theme) {
        let Some(player) = &mut self.player else {
            return;
        };
        let size = player.stage();
        let size = vec2(size.width as f32, size.height as f32);
        let room = ui.max_rect().shrink(DEVICE_EDGE);
        let zoom = match self.fits {
            true => (room.size() / size).min_elem().clamp(0.01, 1.0),
            false => 1.0,
        };
        let scale = ui.pixels_per_point();
        let area = Rect::from_center_size(room.center(), size * zoom).round_to_pixels(scale);
        // The device and the shade below an overlay are dark in both themes.
        let edge = Stroke::new(DEVICE_EDGE, tokens::DARK.surface_field);
        let round = CornerRadius::same(DEVICE_EDGE as u8);
        ui.painter()
            .rect_stroke(area, round, edge, StrokeKind::Outside);

        let response = ui.interact(area, Id::unique("stage"), Sense::click_and_drag());
        let now = ui.input(|input| input.time);
        // First the time until now, so that what an event starts begins at zero.
        let passed = now - self.last.replace(now).unwrap_or(now);
        let mut reactions = vec![player.tick(passed * 1000.0)];
        let mut events = events(ui, response.contains_pointer(), area.min, zoom);
        events.extend(wheel(ui, response.contains_pointer(), area.min, zoom));
        reactions.extend(events.into_iter().map(|event| player.handle(event)));
        for reaction in reactions {
            match reaction {
                Reaction::None => {}
                Reaction::Missed => self.missed = Some(now),
                Reaction::Open(link) => self.link = Some(link),
            }
        }
        if let Some(delay) = player.next_change() {
            let delay = Duration::from_secs_f64(delay / 1000.0);
            ui.ctx().request_repaint_after(delay);
        }
        let painter = ui.painter().with_clip_rect(area);
        let view = player.view();
        for shown in &view {
            let dark = tokens::DARK
                .surface_app
                .gamma_multiply(0.5 * shown.dim as f32);
            painter.rect_filled(area, 0.0, dark);
            let at = area.min + vec2(shown.at.x as f32, shown.at.y as f32) * zoom;
            let size = vec2(shown.area.width() as f32, shown.area.height() as f32) * zoom;
            let rect = Rect::from_min_size(at.round_to_pixels(scale), size);
            let Some(texture) = picture(&mut self.pictures, ui.ctx(), shown, zoom * scale) else {
                continue;
            };
            // egui multiplies the picture with a color, and white changes nothing.
            let tint = Color32::WHITE.gamma_multiply(shown.opacity as f32);
            painter.image(texture, rect, WHOLE, tint);
        }
        let Some(missed) = self.missed.filter(|missed| now - missed < HINT_TIME) else {
            return;
        };
        let strength = 1.0 - (now - missed) / HINT_TIME;
        for spot in player.hotspots() {
            let place = |x: f64, y: f64| area.min + vec2(x as f32, y as f32) * zoom;
            let spot = Rect::from_min_max(place(spot.x0, spot.y0), place(spot.x1, spot.y1));
            let color = theme.accent.gamma_multiply(0.4 * strength as f32);
            painter.rect_filled(spot, 0.0, color);
        }
        ui.ctx().request_repaint();
    }
}

/// What happened on the stage since the last frame. `is_over` is false while something else is
/// in front.
fn events(ui: &Ui, is_over: bool, origin: Pos2, zoom: f32) -> Vec<PlayerEvent> {
    let place = |at: Pos2| {
        let Vec2 { x, y } = (at - origin) / zoom;
        kurbo::Point::new(x.into(), y.into())
    };
    let event = |event: &Event| match *event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            ..
        } => match pressed {
            true => is_over.then(|| PlayerEvent::Press(place(pos))),
            false => Some(PlayerEvent::Release(place(pos))),
        },
        Event::PointerMoved(at) => Some(PlayerEvent::Move(place(at))),
        Event::PointerGone => Some(PlayerEvent::Move(kurbo::Point::new(-1.0, -1.0))),
        Event::Key {
            key,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } => Some(PlayerEvent::Key(shortcuts::written(modifiers, key))),
        _ => None,
    };
    ui.input(|input| input.events.iter().filter_map(event).collect())
}

fn wheel(ui: &Ui, is_over: bool, origin: Pos2, zoom: f32) -> Option<PlayerEvent> {
    let distance = -ui.input(|input| input.smooth_scroll_delta()) / zoom;
    let at = ui.input(|input| input.pointer.hover_pos())? - origin;
    (is_over && distance != Vec2::ZERO).then(|| PlayerEvent::Scroll {
        at: kurbo::Point::new((at.x / zoom).into(), (at.y / zoom).into()),
        by: kurbo::Vec2::new(distance.x.into(), distance.y.into()),
    })
}

/// Moving a screen does not draw it again, because its place is not part of the picture.
///
/// shortcut: the window waits while a picture is drawn, use the renderer of the canvas when a
/// prototype has screens that take too long.
fn picture(
    pictures: &mut Vec<Picture>,
    ctx: &Context,
    shown: &Shown,
    scale: f32,
) -> Option<eframe::egui::TextureId> {
    let scale = f64::from(scale);
    let view = Affine::scale(scale) * Affine::translate(-shown.area.origin().to_vec2());
    let size = shown.area.size() * scale;
    let size = [size.width, size.height].map(|side| side.round().max(1.0) as u32);
    let found = pictures.iter().position(|picture| {
        Arc::ptr_eq(&picture.scene, &shown.scene) && picture.view == view && picture.size == size
    });
    let picture = match found {
        Some(index) => pictures.remove(index),
        None => {
            let pixmap = draftnook_render::render_page(&shown.scene, view, size[0], size[1])?;
            Picture {
                scene: Arc::clone(&shown.scene),
                view,
                size,
                texture: ctx.load_texture("screen", image(&pixmap), TextureOptions::LINEAR),
            }
        }
    };
    let id = picture.texture.id();
    // The ones that were used last are at the end.
    pictures.push(picture);
    if pictures.len() > PICTURES {
        pictures.remove(0);
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect as PageRect;
    use draftnook_doc::{Document, Flow, Node, Op, PageProp, Parent};
    use draftnook_ui::tokens::{DARK, LIGHT};

    #[test]
    fn an_open_prototype_gets_the_new_theme() {
        let editor = Editor::new(Document::new());
        let present = Present::new(DARK, &editor, Arc::default(), String::new());
        let ctx = Context::default();
        draftnook_ui::apply(&ctx, &LIGHT, draftnook_text::INTER);
        let output = ctx.run_ui(Default::default(), |ui| {
            present.show(ui.ctx(), &LIGHT, &editor);
        });
        output.drop_without_applying_deltas();
        assert!(!lock(&present.0).theme.is_dark);
    }

    #[test]
    fn a_restart_takes_the_design_as_it_is_now() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let rect = PageRect::new(0.0, 0.0, 100.0, 100.0);
        let frame = Node::frame(Parent::Page(page), "First", rect);
        let start = document.add_node(frame).unwrap();
        let mut editor = Editor::new(document);
        let present = Present::new(DARK, &editor, Arc::default(), String::new());
        assert!(lock(&present.0).player.is_none());

        let name = "Flow 1".to_owned();
        let prop = PageProp::Flows(vec![Flow { name, start }]);
        editor.edit(Some(draftnook_editor::Edit::finished(vec![Op::SetPage {
            page,
            prop,
        }])));
        assert!(lock(&present.0).player.is_none());
        lock(&present.0).restart(&editor);
        assert!(lock(&present.0).player.is_some());
    }
}
