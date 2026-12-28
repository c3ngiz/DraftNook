//! Finds fonts, and keeps finished layouts.

use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use cosmic_text::fontdb::{Database, Language, Source};
use cosmic_text::{CacheKey, FontSystem, Weight};
use draftnook_doc::TextContent;
use draftnook_doc::kurbo::Size;
use swash::scale::ScaleContext;
use swash::{FontRef, tag_from_bytes};

use crate::glyph::GlyphShape;
use crate::layout::{self, TextLayout};
use crate::run::FontId;

/// The font of the interface, and the default for text layers.
pub static INTER: &[u8] = include_bytes!("../assets/InterVariable.ttf");

/// shortcut: all layouts are forgotten when there are this many. Keep the ones used last
/// when documents with more text layers become slow.
const MAX_LAYOUTS: usize = 5_000;

/// Finds fonts and turns text into lines of glyphs. Finished layouts are kept, so that
/// asking again costs almost nothing.
pub struct Fonts {
    // Shaping changes caches inside cosmic-text. With the lock, `&Fonts` is enough for it.
    state: Mutex<State>,
}

pub(crate) struct State {
    pub system: FontSystem,
    pub scaler: ScaleContext,
    pub shapes: HashMap<CacheKey, Arc<GlyphShape>>,
    layouts: HashMap<String, Arc<TextLayout>>,
    families: Arc<[FontFamily]>,
}

/// A font with all its weights, for example "Inter".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFamily {
    pub name: String,
    /// The weights to choose from, from thin to black.
    pub weights: Vec<u16>,
    /// Variable fonts also have everything between their weights.
    variable: Option<RangeInclusive<u16>>,
}

pub struct FontFile {
    pub bytes: Vec<u8>,
    /// Some files contain several fonts.
    pub index: u32,
}

impl FontFamily {
    /// The weight that is shown instead if the font does not have this one.
    pub fn nearest_weight(&self, weight: u16) -> u16 {
        if let Some(range) = &self.variable {
            return weight.clamp(*range.start(), *range.end());
        }
        let weights = self.weights.iter().copied();
        weights
            .min_by_key(|own| own.abs_diff(weight))
            .unwrap_or(400)
    }
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    /// Only knows Inter.
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State::new(Database::new())),
        }
    }

    /// Finds all installed fonts. This takes a moment, so it belongs in its own thread.
    pub fn load_installed(&self) {
        let mut fonts = Database::new();
        fonts.load_system_fonts();
        let new = State::new(fonts);
        *self.lock() = new;
    }

    /// The file of a font that a layout used. `None` if its license forbids to put it into
    /// other files.
    pub fn file(&self, font: FontId) -> Option<FontFile> {
        let mut state = self.lock();
        let weight = Weight(font.weight);
        let loaded = state.system.get_font(font.id, weight)?;
        let index = state.system.db().face(font.id)?.index;
        can_embed(loaded.as_swash()).then(|| FontFile {
            bytes: loaded.data().to_vec(),
            index,
        })
    }

    /// Sorted by name.
    pub fn families(&self) -> Arc<[FontFamily]> {
        Arc::clone(&self.lock().families)
    }

    /// Whether this family is installed. Others are shown as Inter.
    pub fn has_family(&self, name: &str) -> bool {
        self.lock()
            .families
            .iter()
            .any(|family| family.name == name)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic somewhere else does not damage the caches.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `size` is the size of the layer. Which parts of it count depends on the sizing.
    pub fn layout(&self, content: &TextContent, size: Size) -> Arc<TextLayout> {
        let mut state = self.lock();
        let key = format!("{content:?} {size:?}");
        if let Some(layout) = state.layouts.get(&key) {
            return Arc::clone(layout);
        }
        if state.layouts.len() >= MAX_LAYOUTS {
            state.layouts.clear();
        }
        let layout = Arc::new(layout::layout(&mut state, content, size));
        state.layouts.insert(key, Arc::clone(&layout));
        layout
    }
}

/// Reads the permissions in the table "OS/2". Old fonts without them have no limits.
fn can_embed(font: FontRef) -> bool {
    let table = font.table(tag_from_bytes(b"OS/2"));
    let flags = table.and_then(|table| table.get(8..10));
    let flags = flags.map_or(0, |bytes| u16::from_be_bytes([bytes[0], bytes[1]]));
    // Forbidden, only as a whole, or only as pictures.
    flags & 0xF != 0x2 && flags & 0x300 == 0
}

/// Adds the font of the app. It replaces an installed one, so that texts have the same
/// size on every computer.
fn add_inter(fonts: &mut Database) {
    let name = || {
        (
            TextContent::DEFAULT_FAMILY.to_owned(),
            Language::English_UnitedStates,
        )
    };
    let installed = fonts.faces().filter(|face| face.families.contains(&name()));
    for id in installed.map(|face| face.id).collect::<Vec<_>>() {
        fonts.remove_face(id);
    }
    for id in fonts.load_font_source(Source::Binary(Arc::new(INTER))) {
        // The file calls itself "Inter Variable".
        if let Some(mut face) = fonts.face(id).cloned() {
            face.families = vec![name()];
            fonts.remove_face(id);
            fonts.push_face_info(face);
        }
    }
}

impl State {
    fn new(mut fonts: Database) -> Self {
        add_inter(&mut fonts);
        let families = families(&fonts);
        // The language decides between Chinese and Japanese shapes of the same character.
        let system = FontSystem::new_with_locale_and_db("en-US".to_owned(), fonts);
        Self {
            system,
            scaler: ScaleContext::new(),
            shapes: HashMap::new(),
            layouts: HashMap::new(),
            families,
        }
    }

    /// The font and weight to show for what the document asks for. A missing font is
    /// shown as Inter.
    pub fn resolve(&self, family: &str, weight: u16) -> (String, u16) {
        let find = |name: &str| self.families.iter().find(|family| family.name == name);
        let family = find(family).or_else(|| find(TextContent::DEFAULT_FAMILY));
        family.map_or_else(
            || (TextContent::DEFAULT_FAMILY.to_owned(), weight),
            |family| (family.name.clone(), family.nearest_weight(weight)),
        )
    }
}

fn families(fonts: &Database) -> Arc<[FontFamily]> {
    let mut families = BTreeMap::new();
    for face in fonts.faces() {
        // The first name is the English one. Windows hides fonts that start with "@".
        let name = face.families.first().map(|(name, _)| name.clone());
        let Some(name) = name.filter(|name| !name.starts_with(['@', '.'])) else {
            continue;
        };
        let range = fonts.with_face_data(face.id, |data, index| {
            let font = swash::FontRef::from_index(data, index as usize)?;
            let axis = font.variations().find_by_tag(tag_from_bytes(b"wght"))?;
            let range = axis.min_value().max(1.0) as u16..=axis.max_value() as u16;
            (!range.is_empty()).then_some(range)
        });
        let sort = (name.to_lowercase(), name.clone());
        let family = families.entry(sort).or_insert_with(|| FontFamily {
            name,
            weights: vec![],
            variable: None,
        });
        match range.flatten() {
            Some(range) => {
                let steps = (100..=900).step_by(100).filter(|step| range.contains(step));
                let count = family.weights.len();
                family.weights.extend(steps);
                // Some variable fonts sit entirely between the usual weight steps.
                if family.weights.len() == count {
                    family
                        .weights
                        .push(face.weight.0.clamp(*range.start(), *range.end()));
                }
                family.variable = Some(range);
            }
            None => family.weights.push(face.weight.0),
        }
    }
    let mut families: Vec<_> = families.into_values().collect();
    for family in &mut families {
        family.weights.sort_unstable();
        family.weights.dedup();
    }
    families.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_font_or_weight_is_replaced() {
        let state = State::new(Database::new());
        assert_eq!(state.families.len(), 1);
        assert_eq!(state.families[0].weights.len(), 9);
        assert_eq!(state.resolve("Inter", 650), ("Inter".to_owned(), 650));
        assert_eq!(state.resolve("Not here", 1000), ("Inter".to_owned(), 900));

        let family = FontFamily {
            name: "Fixed".to_owned(),
            weights: vec![400, 700],
            variable: None,
        };
        let nearest = [100, 500, 600, 900].map(|weight| family.nearest_weight(weight));
        assert_eq!(nearest, [400, 400, 700, 700]);
    }

    /// Computers differ in their fonts, so this only tests what is the same everywhere.
    #[test]
    fn installed_fonts_are_added() {
        let fonts = Fonts::new();
        let before = fonts.layout(&TextContent::new("Größe"), Size::ZERO);
        fonts.load_installed();
        let families = fonts.families();
        assert!(families.iter().any(|family| family.name == "Inter"));
        assert!(families.iter().all(|family| !family.weights.is_empty()));
        let after = fonts.layout(&TextContent::new("Größe"), Size::ZERO);
        // The fonts have other numbers now, but the letters are the same.
        assert_eq!(&before.lines, &after.lines);
        assert_eq!(before.path, after.path);
    }
}
