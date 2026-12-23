//! The saved document: nodes, pages, styles, variables, operations and undo.

mod asset;
mod auto_layout;
mod bind;
mod blend;
mod board;
mod code_block;
mod color;
mod component;
mod connector;
mod constraints;
mod copies;
mod deck;
mod document;
mod effect;
mod export;
mod expression;
mod gradient;
mod grid;
mod group;
mod guide;
mod handoff;
mod history;
mod home_screen;
mod id;
mod library;
mod node;
mod op;
mod outline;
mod property;
mod prototype;
mod resolve;
mod route;
pub mod sample;
mod scale;
mod style;
mod table;
mod text;
mod validate;
mod variable;
mod variant;

pub use asset::{Asset, AssetId, ImageFormat, ImageMode, MAX_IMAGE_PIXELS};
pub use auto_layout::{Align, Alignment, AutoLayout, Direction, Gap, Limits, Sizing, sizing_of};
pub use bind::BindTarget;
pub use blend::BlendMode;
pub use board::{BoardLayer, BoardShape, DocumentKind};
pub use code_block::{CodeBlock, CodeLanguage};
pub use color::{Color, InvalidColor};
pub use component::{Component, Instance, Override, web_link};
pub use connector::{Anchor, Connector};
pub use constraints::Constraint;
pub use copies::{Copy, EnabledLibrary, Libraries};
pub use deck::SLIDE_SIZE;
pub use document::{Document, NodeId, Page, PageId, RulerLines};
pub use effect::{Blur, Effect, EffectKind, Glass, Noise, Progress, Shadow, Texture};
pub use export::{ExportFormat, ExportScale, ExportSetting, InvalidScale};
pub use expression::ExpressionError;
pub use gradient::{Gradient, GradientKind, GradientStop};
pub use grid::{Grid, GridPlacement, InvalidTrack, MAX_TRACKS, Track};
pub use guide::{GuideKind, GuideTracks, LayoutGuide, MAX_GUIDE_TRACKS};
pub use handoff::{Annotation, Ready, Topic};
pub use history::History;
pub use home_screen::home_screens;
pub use id::FileId;
pub use library::{Item, ItemContent, ItemId, ItemKind, Library};
pub use node::{
    BooleanOperation, Dashes, Fill, LineCap, LineEnd, LineJoin, MAX_LENGTH, MaskMode, Node,
    NodeKind, Paint, Parent, Stroke, StrokePosition, Transform,
};
pub use op::{Op, OpError, PageProp, Prop, Subtree};
pub use property::{Property, PropertyId, PropertyKind, PropertyValue};
pub use table::{Table, TableEdit};
pub use variant::{Variant, combined_names, parse_variant, variant_name};

pub use outline::{FillRule, Outline};
pub use prototype::{
    Action, Branch, Device, Easing, Flow, Interaction, MAX_CONDITIONS, Overlay, OverlayPlace,
    Scroll, Side, Transition, TransitionKind, Trigger, WhenScrolled,
};
pub use resolve::Origin;
pub use text::{TextAlign, TextCase, TextContent, TextList, TextSizing, VerticalAlign};

pub use scale::Unscaled;
pub use style::{Style, StyleId, StyleKind, StyleValue, TextStyle};
pub use variable::{
    Collection, CollectionId, Mode, ModeId, Modes, Variable, VariableId, VariableKind,
    VariableValue,
};

/// Positions, sizes and transforms, so that other crates use the same version.
pub use kurbo;
