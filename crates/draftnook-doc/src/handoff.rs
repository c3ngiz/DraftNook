//! What a designer tells the developers. None of it is a part of the design itself, so no
//! export contains it.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A note for whoever builds this layer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Annotation {
    pub text: String,
    #[serde(default)]
    pub topic: Topic,
    /// As it was typed or read from a file. Only `web_link` says whether to open it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
}

/// The part of a layer that a note is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Topic {
    #[default]
    Everything,
    Size,
    Layout,
    Text,
    Color,
    Behavior,
}

impl Topic {
    pub const ALL: [Self; 6] = [
        Self::Everything,
        Self::Size,
        Self::Layout,
        Self::Text,
        Self::Color,
        Self::Behavior,
    ];
}

impl fmt::Display for Topic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// Says that a frame can be built.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ready {
    /// In seconds since 1970.
    pub since: u64,
    /// Stands for what the frame looked like then. Another value means that something has
    /// changed.
    pub fingerprint: String,
}
