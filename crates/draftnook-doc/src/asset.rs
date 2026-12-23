//! Images that belong to the document. A layer only names one, so an image that is used
//! many times is stored once.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Document, Fill, Node, OpError, Paint};

/// The SHA-256 of the content. The same image always gets the same name, and a changed
/// one can be noticed.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct AssetId([u8; 32]);

/// An image file as it was added, together with what is needed without decoding it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub format: ImageFormat,
    /// In pixels, after turning it as the camera asked for.
    pub width: u32,
    pub height: u32,
    /// Not in the JSON, but in a file of its own. The `Arc` makes copies cheap.
    #[serde(skip)]
    pub bytes: Arc<[u8]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageFormat {
    Png,
    Jpeg,
    WebP,
}

impl AssetId {
    fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }
}

impl Document {
    pub fn asset(&self, id: AssetId) -> Option<&Asset> {
        self.assets.get(&id)
    }

    /// This is not a change that can be undone. An image without a layer that uses it
    /// has no effect and is not saved. It stays in memory, in case undo needs it.
    pub fn add_asset(&mut self, asset: Asset) -> AssetId {
        let id = AssetId::of(&asset.bytes);
        self.assets.insert(id, asset);
        id
    }

    /// The images that layers use.
    pub fn used_assets(&self) -> BTreeSet<AssetId> {
        self.nodes.values().flat_map(Node::assets).collect()
    }

    pub fn remove_unused_assets(&mut self) {
        let used = self.used_assets();
        self.assets.retain(|id, _| used.contains(id));
    }

    /// Fetches the content of all images after reading the JSON. Fails if one is not
    /// what its name promises.
    pub fn load_assets<E: From<OpError>>(
        &mut self,
        mut load: impl FnMut(AssetId) -> Result<Vec<u8>, E>,
    ) -> Result<(), E> {
        for (id, asset) in &mut self.assets {
            let bytes = load(*id)?;
            if AssetId::of(&bytes) != *id {
                return Err(OpError::MissingAsset.into());
            }
            asset.bytes = bytes.into();
        }
        Ok(())
    }

    pub(crate) fn check_assets(
        &self,
        mut used: impl Iterator<Item = AssetId>,
    ) -> Result<(), OpError> {
        if used.all(|id| self.assets.contains_key(&id)) {
            Ok(())
        } else {
            Err(OpError::MissingAsset)
        }
    }
}

impl Node {
    pub(crate) fn assets(&self) -> impl Iterator<Item = AssetId> {
        let strokes = self.strokes.iter().map(|stroke| &stroke.fill);
        self.fills.iter().chain(strokes).filter_map(Fill::asset)
    }
}

impl Fill {
    pub fn asset(&self) -> Option<AssetId> {
        match &self.paint {
            Paint::Image { asset, .. } => Some(*asset),
            Paint::Solid(_) => None,
        }
    }
}

/// Without the bytes, which nobody wants to read.
impl fmt::Debug for Asset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { width, height, .. } = self;
        write!(f, "{:?} {width} x {height}", self.format)
    }
}

impl fmt::Debug for AssetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AssetId({self})")
    }
}

impl fmt::Display for AssetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl From<AssetId> for String {
    fn from(id: AssetId) -> Self {
        id.to_string()
    }
}

impl TryFrom<String> for AssetId {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl FromStr for AssetId {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        const ERROR: &str = "an image name must have 64 digits from 0 to f";
        if text.len() != 64 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(ERROR);
        }
        let mut bytes = [0; 32];
        for (index, byte) in bytes.iter_mut().enumerate() {
            let digits = &text[2 * index..2 * index + 2];
            *byte = u8::from_str_radix(digits, 16).map_err(|_| ERROR)?;
        }
        Ok(Self(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, ImageMode, Op, Parent, Prop};
    use kurbo::Rect;

    fn asset(content: &[u8]) -> Asset {
        Asset {
            format: ImageFormat::Png,
            width: 10,
            height: 10,
            bytes: content.into(),
        }
    }

    #[test]
    fn the_same_image_is_stored_once() {
        let mut document = Document::new();
        let [first, second, other] =
            [b"a", b"a", b"b"].map(|content| document.add_asset(asset(content)));
        assert_eq!(first, second);
        assert_ne!(first, other);
        assert_eq!(document.assets.len(), 2);
    }

    #[test]
    fn names_can_be_written_and_read() {
        let id = AssetId::of(b"a");
        assert!(id.to_string().starts_with("ca978112ca1bbdca"));
        assert_eq!(id.to_string().parse(), Ok(id));
        for wrong in ["", &"+f".repeat(32), &"\u{fc}".repeat(32), &"0".repeat(65)] {
            assert!(wrong.parse::<AssetId>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn layers_can_only_use_images_of_the_document() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let mut node = Node::rectangle(page, "Image", rect, Color::hex(0));
        let plain = document.add_node(node.clone()).unwrap();
        node.fills[0].paint = Paint::Image {
            asset: AssetId::of(b"a"),
            mode: ImageMode::Fill,
        };
        assert_eq!(document.add_node(node.clone()), None);
        let set = Op::Set {
            node: plain,
            prop: Prop::Fills(node.fills.clone()),
        };
        assert_eq!(document.apply(set.clone()), Err(OpError::MissingAsset));

        document.add_asset(asset(b"a"));
        document.add_asset(asset(b"b"));
        assert!(document.apply(set).is_ok());
        document.remove_unused_assets();
        assert_eq!(document.assets.len(), 1);
        assert_eq!(document.validate(), Ok(()));
        document.assets.clear();
        assert_eq!(document.validate(), Err(OpError::MissingAsset));
    }
}
