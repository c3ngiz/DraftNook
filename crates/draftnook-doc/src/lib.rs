//! The saved document: layers, pages, styles, variables, operations and undo.
//!
//! `document` holds everything, `node` is one layer, and every change is an `op` that
//! `history` can undo. What a layer consists of is in the folders: `look`, `layout`,
//! `components`, `variables`, `boards` and `libraries`.

mod boards;
mod components;
mod document;
mod export;
mod handoff;
mod history;
mod id;
mod layout;
mod libraries;
mod look;
mod node;
mod op;
mod prototype;
mod resolve;
pub mod sample;
mod validate;
mod variables;

pub use document::{Document, NodeId, Page, PageId, RulerLines};
pub use export::{ExportFormat, ExportScale, ExportSetting, InvalidScale};
pub use handoff::{Annotation, Ready, Topic};
pub use history::{History, Mark};
pub use id::FileId;
pub use node::{BooleanOperation, LineEnd, MAX_LENGTH, MaskMode, Node, NodeKind, Parent};
pub use op::{Op, OpError, PageProp, Prop, Subtree};
pub use prototype::{
    Action, Branch, Device, Easing, Flow, Interaction, MAX_CONDITIONS, Overlay, OverlayPlace,
    Scroll, Side, Transition, TransitionKind, Trigger, WhenScrolled,
};
pub use resolve::Origin;
pub use sample::home_screen::home_screens;

pub use look::asset::{Asset, AssetId, ImageFormat, ImageMode, MAX_IMAGE_PIXELS};
pub use look::blend::BlendMode;
pub use look::color::{Color, InvalidColor};
pub use look::effect::{
    Blur, Effect, EffectKind, FadeStop, Glass, MaskFade, Noise, Progress, Shadow, Texture,
};
pub use look::gradient::{Gradient, GradientKind, GradientStop};
pub use look::outline::{FillRule, Outline};
pub use look::paint::{Dashes, Fill, LineCap, LineJoin, Paint, Stroke, StrokePosition};
pub use look::text::{TextAlign, TextCase, TextContent, TextList, TextSizing, VerticalAlign};

pub use layout::auto_layout::{
    Align, Alignment, AutoLayout, Direction, Gap, Limits, Sizing, sizing_of,
};
pub use layout::constraints::Constraint;
pub use layout::grid::{Grid, GridPlacement, InvalidTrack, MAX_TRACKS, Track};
pub use layout::guide::{GuideKind, GuideTracks, LayoutGuide, MAX_GUIDE_TRACKS};
pub use layout::scale::Unscaled;
pub use layout::transform::Transform;

pub use components::component::{Component, Instance, Override, web_link};
pub use components::property::{Property, PropertyId, PropertyKind, PropertyValue};
pub use components::variant::{Variant, combined_names, variant_name};

pub use variables::bind::BindTarget;
pub use variables::expression::ExpressionError;
pub use variables::style::{Style, StyleId, StyleKind, StyleValue, TextStyle};
pub use variables::variable::{
    Collection, CollectionId, Mode, ModeId, Modes, Variable, VariableId, VariableKind,
    VariableValue,
};

pub use boards::board::{BoardLayer, BoardShape, DocumentKind};
pub use boards::code_block::{CodeBlock, CodeLanguage};
pub use boards::connector::{Anchor, Connector};
pub use boards::deck::SLIDE_SIZE;
pub use boards::table::{Table, TableEdit};

pub use libraries::copies::{Copy, EnabledLibrary, Libraries};
pub use libraries::library::{Item, ItemContent, ItemId, ItemKind, Library};

/// Positions, sizes and transforms, so that other crates use the same version.
pub use kurbo;
