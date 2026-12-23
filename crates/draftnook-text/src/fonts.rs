use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use cosmic_text::fontdb::{Database, Source};
use cosmic_text::{CacheKey, FontSystem, SwashCache};
use draftnook_doc::TextContent;
use draftnook_doc::kurbo::{BezPath, Size};

use crate::layout::{self, TextLayout};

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
    pub scaler: SwashCache,
    pub outlines: HashMap<CacheKey, Arc<BezPath>>,
    layouts: HashMap<String, Arc<TextLayout>>,
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    /// Only knows Inter.
    pub fn new() -> Self {
        let mut fonts = Database::new();
        fonts.load_font_source(Source::Binary(Arc::new(INTER)));
        // The language decides between Chinese and Japanese shapes of the same character.
        let system = FontSystem::new_with_locale_and_db("en-US".to_owned(), fonts);
        Self {
            state: Mutex::new(State {
                system,
                scaler: SwashCache::new(),
                outlines: HashMap::new(),
                layouts: HashMap::new(),
            }),
        }
    }

    /// `size` is the size of the layer. Which parts of it count depends on the sizing.
    pub fn layout(&self, content: &TextContent, size: Size) -> Arc<TextLayout> {
        // A panic somewhere else does not damage the caches.
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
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
