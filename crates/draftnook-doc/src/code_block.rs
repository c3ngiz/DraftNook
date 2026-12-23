//! Program code on a board.

use serde::{Deserialize, Serialize};

use crate::{TextContent, TextSizing};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodeBlock {
    /// Decides which words get a color.
    pub language: CodeLanguage,
    pub text: TextContent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodeLanguage {
    /// Everything has the same color.
    Plain,
    Css,
    /// TypeScript, too.
    JavaScript,
    Json,
    Python,
    Rust,
}

impl CodeLanguage {
    pub const ALL: [(Self, &str); 6] = [
        (Self::Plain, "Plain text"),
        (Self::Css, "CSS"),
        (Self::JavaScript, "JavaScript"),
        (Self::Json, "JSON"),
        (Self::Python, "Python"),
        (Self::Rust, "Rust"),
    ];
}

impl CodeBlock {
    /// A font with letters of the same width. Every Windows has it.
    pub const FAMILY: &str = "Consolas";

    pub fn new(language: CodeLanguage) -> Self {
        let text = TextContent {
            family: Self::FAMILY.to_owned(),
            size: 14.0,
            // A line only ends where its author wants it to.
            sizing: TextSizing::AutoWidth,
            ..TextContent::new("")
        };
        Self { language, text }
    }
}
