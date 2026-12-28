//! Images that belong to the document. A layer only names one, so an image that is used
//! many times is stored once.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use kurbo::{Point, Rect, Size, Vec2};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Document, Fill, Node, NodeKind, OpError, Paint};

/// Larger pictures are refused, before they need all of the memory.
pub const MAX_IMAGE_PIXELS: u64 = 100_000_000;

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
    Avif,
}

/// How a picture is placed in a layer of another size.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ImageMode {
    /// Covers the layer. What sticks out is cut off, equally on both sides.
    Fill,
    /// Shows the entire picture. The rest of the layer stays empty.
    Fit,
    /// Stretches this part of the picture over the layer. (0, 0) is the top left corner of
    /// the picture, and (1, 1) the bottom right one.
    Crop(Rect),
    /// Repeats the picture. At a scale of 1, one pixel is one unit.
    Tile { scale: f64 },
}

impl ImageMode {
    /// Where the entire picture lies in the coordinates of a layer. For tiles, this is the
    /// first one.
    pub fn area(self, picture: Size, layer: Size) -> Rect {
        let scale = Vec2::new(layer.width / picture.width, layer.height / picture.height);
        let centered = |scale: f64| {
            let size = picture * scale;
            let origin = (layer.to_vec2() - size.to_vec2()) / 2.0;
            Rect::from_origin_size(origin.to_point(), size)
        };
        match self {
            Self::Fill => centered(scale.x.max(scale.y)),
            Self::Fit => centered(scale.x.min(scale.y)),
            Self::Crop(part) => {
                let size = Size::new(layer.width / part.width(), layer.height / part.height());
                let origin = Point::new(-part.x0 * size.width, -part.y0 * size.height);
                Rect::from_origin_size(origin, size)
            }
            Self::Tile { scale } => (picture * scale).to_rect(),
        }
    }

    /// The mode that shows the same as this one now, but can be moved freely.
    pub fn to_crop(self, picture: Size, layer: Size) -> Self {
        Self::showing(self.area(picture, layer), layer)
    }

    /// The mode for which `area` returns this area.
    pub fn showing(area: Rect, layer: Size) -> Self {
        Self::Crop(Rect::from_origin_size(
            (-area.x0 / area.width(), -area.y0 / area.height()),
            (layer.width / area.width(), layer.height / area.height()),
        ))
    }

    pub(crate) fn is_valid(self) -> bool {
        // Tiny values would enlarge the picture without a limit.
        match self {
            Self::Fill | Self::Fit => true,
            Self::Crop(area) => {
                let sizes = [area.width(), area.height()];
                let places = [area.x0.abs(), area.y0.abs()];
                sizes.iter().all(|size| (0.001..=1000.0).contains(size))
                    && places.iter().all(|place| *place <= 1000.0)
            }
            Self::Tile { scale } => (0.01..=100.0).contains(&scale),
        }
    }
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

    pub fn add_assets_of(&mut self, other: &Self) {
        self.assets.extend(other.assets.clone());
    }

    /// The images that layers use.
    pub fn used_assets(&self) -> BTreeSet<AssetId> {
        let styles = self.styles.iter().flat_map(|style| style.value.fills());
        let styles = styles.filter_map(Fill::asset);
        self.nodes
            .values()
            .flat_map(Node::assets)
            .chain(styles)
            .collect()
    }

    pub fn remove_unused_assets(&mut self) {
        let used = self.used_assets();
        self.assets.retain(|id, _| used.contains(id));
    }

    /// Replaces assets with new versions (for example, re-encoded into a smaller format)
    /// and updates every fill, stroke, style and instance override that points to them.
    pub fn replace_assets(&mut self, replacements: BTreeMap<AssetId, Asset>) {
        if replacements.is_empty() {
            return;
        }
        let mut id_map = BTreeMap::new();
        for (old, asset) in replacements {
            let new = self.add_asset(asset);
            id_map.insert(old, new);
        }
        for node in self.nodes.values_mut() {
            for fill in node.paints_mut() {
                fill.replace_asset(&id_map);
            }
            if let NodeKind::Instance(instance) = &mut node.kind {
                for change in &mut instance.overrides {
                    change.prop.replace_assets(&id_map);
                }
            }
        }
        for style in &mut self.styles {
            for fill in style.value.fills_mut() {
                fill.replace_asset(&id_map);
            }
        }
        self.remove_unused_assets();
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
        if used.all(|id| {
            self.asset(id)
                .is_some_and(|asset| asset.width > 0 && asset.height > 0)
        }) {
            Ok(())
        } else {
            Err(OpError::MissingAsset)
        }
    }
}

impl Node {
    /// The images in its fills and strokes.
    pub fn assets(&self) -> impl Iterator<Item = AssetId> {
        let changes = self.instance().into_iter();
        let changes = changes.flat_map(|instance| &instance.overrides);
        let changed = changes.flat_map(|change| change.prop.assets());
        self.paints().filter_map(Fill::asset).chain(changed)
    }
}

impl Fill {
    pub fn asset(&self) -> Option<AssetId> {
        match &self.paint {
            Paint::Image { asset, .. } => Some(*asset),
            Paint::Solid(_) | Paint::Gradient(_) | Paint::Pattern { .. } => None,
        }
    }

    pub(crate) fn replace_asset(&mut self, map: &BTreeMap<AssetId, AssetId>) {
        if let Paint::Image { asset, .. } = &mut self.paint
            && let Some(&replacement) = map.get(asset)
        {
            *asset = replacement;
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
    use crate::{Color, Op, Parent, Prop};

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
    fn modes_place_the_picture() {
        let picture = Size::new(200.0, 100.0);
        let layer = Size::new(50.0, 50.0);
        let area = |mode: ImageMode| mode.area(picture, layer);
        assert_eq!(area(ImageMode::Fill), Rect::new(-25.0, 0.0, 75.0, 50.0));
        assert_eq!(area(ImageMode::Fit), Rect::new(0.0, 12.5, 50.0, 37.5));
        // The right half fills the layer.
        let half = ImageMode::Crop(Rect::new(0.5, 0.0, 1.0, 1.0));
        assert_eq!(area(half), Rect::new(-50.0, 0.0, 50.0, 50.0));
        for mode in [ImageMode::Fill, ImageMode::Fit, half] {
            assert_eq!(area(mode.to_crop(picture, layer)), area(mode));
        }
        let tile = ImageMode::Tile { scale: 0.1 };
        assert_eq!(area(tile), Rect::new(0.0, 0.0, 20.0, 10.0));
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

    #[test]
    fn replacing_assets_updates_fills_and_removes_old_asset() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let old = document.add_asset(asset(b"old"));
        let mut node = Node::rectangle(
            page,
            "Photo",
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::hex(0),
        );
        node.fills[0].paint = Paint::Image {
            asset: old,
            mode: ImageMode::Fill,
        };
        let node_id = document.add_node(node).unwrap();

        let replacement = Asset {
            format: ImageFormat::Avif,
            width: 10,
            height: 10,
            bytes: b"new".as_slice().into(),
        };
        let expected = AssetId::of(b"new");
        document.replace_assets(BTreeMap::from([(old, replacement)]));

        assert_eq!(document.asset(old), None);
        assert_eq!(document.asset(expected).unwrap().format, ImageFormat::Avif);
        assert_eq!(
            document.node(node_id).unwrap().fills[0].asset(),
            Some(expected)
        );
        assert_eq!(document.validate(), Ok(()));
    }
}
