//! Shows the slides of a deck on the whole screen (S-8).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use draftnook_doc::kurbo::Size;
use draftnook_doc::{Document, NodeId};
use draftnook_editor::Editor;
use draftnook_text::Fonts;
use eframe::egui::{
    CentralPanel, Color32, ColorImage, Context, CursorIcon, Frame, Id, Key, Rect, Sense,
    TextureHandle, TextureOptions, Ui, ViewportBuilder, ViewportId, vec2,
};

use crate::previews::{WHOLE, picture_of};

/// How long the pointer stays visible after it was moved, in seconds.
const POINTER_TIME: f32 = 2.0;

/// Both windows use it, but never at the same time.
pub struct Slideshow(Arc<Mutex<Show>>);

struct Show {
    title: String,
    /// The deck when the show started.
    document: Document,
    fonts: Arc<Fonts>,
    /// Without the hidden ones.
    slides: Vec<NodeId>,
    index: usize,
    pictures: HashMap<usize, Picture>,
    is_closed: bool,
}

struct Picture {
    size: [u32; 2],
    /// `None` if the slide has no pixels.
    texture: Option<TextureHandle>,
}

impl Slideshow {
    /// Starts with the current slide. `None` if all slides are hidden.
    pub fn new(editor: &Editor, fonts: Arc<Fonts>, title: String) -> Option<Self> {
        let document = editor.document().clone();
        let all = document.slides();
        let is_visible = |id: &NodeId| document.node(*id).is_some_and(|slide| slide.visible);
        let current = editor.current_slide();
        let before = all.iter().take_while(|slide| Some(**slide) != current);
        let index = before.filter(|slide| is_visible(slide)).count();
        let slides: Vec<_> = all.iter().copied().filter(is_visible).collect();
        let last = slides.len().checked_sub(1)?;
        Some(Self(Arc::new(Mutex::new(Show {
            title,
            document,
            fonts,
            slides,
            // Behind the current one, there may be only hidden ones.
            index: index.min(last),
            pictures: HashMap::new(),
            is_closed: false,
        }))))
    }

    /// Call this in every frame of the main window. Returns false once the show is over.
    pub fn show(&self, ctx: &Context) -> bool {
        let title = {
            let show = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if show.is_closed {
                return false;
            }
            show.title.clone()
        };
        let builder = ViewportBuilder::default()
            .with_title(title)
            .with_fullscreen(true);
        let show = Arc::clone(&self.0);
        let id = ViewportId::from_hash_of("slideshow");
        ctx.show_viewport_deferred(id, builder, move |ui, _| {
            let mut show = show.lock().unwrap_or_else(PoisonError::into_inner);
            show.show(ui);
            if show.is_closed {
                ui.ctx().request_repaint_of(ViewportId::ROOT);
            }
        });
        true
    }
}

impl Show {
    fn show(&mut self, ui: &mut Ui) {
        self.is_closed |=
            ui.input(|input| input.key_pressed(Key::Escape) || input.viewport().close_requested());
        self.read_keys(ui);
        let frame = Frame::new().fill(Color32::BLACK);
        CentralPanel::no_frame().frame(frame).show(ui, |ui| {
            let screen = ui.max_rect();
            let click = ui.interact(screen, Id::unique("slide"), Sense::CLICK);
            if click.clicked() {
                self.go_to(self.index + 1);
            }
            let is_new = self.prepare(ui, self.index, screen);
            if let Some(texture) = self
                .pictures
                .get(&self.index)
                .and_then(|it| it.texture.as_ref())
            {
                let size = texture.resolution_vec2() / ui.pixels_per_point();
                let area = Rect::from_center_size(screen.center(), size);
                ui.painter()
                    .image(texture.id(), area, WHOLE, Color32::WHITE);
            }
            if is_new {
                // First the slide that somebody waits for, and in the next frame the others.
                ui.ctx().request_repaint();
            } else {
                self.prepare(ui, self.index + 1, screen);
            }
        });
        let near = self.index.saturating_sub(1)..=self.index + 1;
        self.pictures.retain(|index, _| near.contains(index));
        hide_pointer(ui);
    }

    fn read_keys(&mut self, ui: &Ui) {
        let last = self.slides.len() - 1;
        let is_pressed =
            |keys: &[Key]| ui.input(|input| keys.iter().any(|key| input.key_pressed(*key)));
        if is_pressed(&[Key::ArrowRight, Key::ArrowDown, Key::Space, Key::PageDown]) {
            self.go_to(self.index + 1);
        }
        if is_pressed(&[Key::ArrowLeft, Key::ArrowUp, Key::PageUp]) {
            self.go_to(self.index.saturating_sub(1));
        }
        if is_pressed(&[Key::Home]) {
            self.go_to(0);
        }
        if is_pressed(&[Key::End]) {
            self.go_to(last);
        }
    }

    /// Stays at the last slide.
    fn go_to(&mut self, index: usize) {
        self.index = index.min(self.slides.len() - 1);
    }

    /// Draws a slide, unless it is ready. Returns whether that was necessary.
    fn prepare(&mut self, ui: &Ui, index: usize, screen: Rect) -> bool {
        let Some(id) = self.slides.get(index) else {
            return false;
        };
        let slide = self.document.node(*id).map_or(Size::ZERO, |node| node.size);
        let size = fitted(slide, screen.size() * ui.pixels_per_point());
        let picture = self.pictures.get(&index);
        if picture.is_some_and(|picture| picture.size == size) {
            return false;
        }
        let scene = draftnook_scene::build_layers(&self.document, &[*id], &self.fonts);
        let load = |image: ColorImage| {
            ui.ctx()
                .load_texture("slide", image, TextureOptions::LINEAR)
        };
        let texture = picture_of(&scene, *id, size).map(load);
        self.pictures.insert(index, Picture { size, texture });
        true
    }
}

/// How large the slide can be on this screen, in pixels.
fn fitted(slide: Size, screen: eframe::egui::Vec2) -> [u32; 2] {
    let slide = vec2(slide.width as f32, slide.height as f32).max(vec2(1.0, 1.0));
    let size = slide * (screen / slide).min_elem();
    [size.x, size.y].map(|side| side.round().max(1.0) as u32)
}

fn hide_pointer(ui: &Ui) {
    let still = ui.input(|input| input.pointer.time_since_last_movement());
    let left = POINTER_TIME - still;
    if left > 0.0 {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f32(left));
    } else {
        ui.ctx().set_cursor_icon(CursorIcon::None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{DocumentKind, Op, Prop};
    use draftnook_editor::{Command, Edit};

    #[test]
    fn hidden_slides_are_left_out() {
        let mut deck = Editor::new(Document::of_kind(DocumentKind::Deck));
        deck.run(Command::AddSlide);
        deck.run(Command::AddSlide);
        let slides = deck.document().slides();
        let mut hide = |node| {
            let ops = vec![Op::Set {
                node,
                prop: Prop::Visible(false),
            }];
            deck.edit(Some(Edit { ops, done: true }));
            deck.show_slide(slides[2]);
            Slideshow::new(&deck, Arc::default(), String::new())
        };
        let show = hide(slides[1]).unwrap();
        let mut show = show.0.lock().unwrap();
        assert_eq!((show.slides.len(), show.index), (2, 1));
        show.go_to(2);
        assert_eq!(show.index, 1);
        show.go_to(0);
        assert_eq!(show.index, 0);

        assert_eq!(hide(slides[2]).unwrap().0.lock().unwrap().index, 0);
        assert!(hide(slides[0]).is_none());
    }

    #[test]
    fn a_slide_keeps_its_sides_on_every_screen() {
        let slide = Size::new(1920.0, 1080.0);
        for (screen, expected) in [
            ((1920.0, 1080.0), [1920, 1080]),
            ((3440.0, 1440.0), [2560, 1440]),
            ((1280.0, 1024.0), [1280, 720]),
        ] {
            assert_eq!(fitted(slide, screen.into()), expected);
        }
    }
}
