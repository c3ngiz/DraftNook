//! The local MCP server for AI agents and scripts.
//!
//! It runs in its own thread, but never touches the document. Each tool puts its work into
//! a queue, and the app does it between two frames.
//!
//! `server` checks who gets in, `tools` lists what agents can call, `catalog` has the short
//! texts for that, and `queue` brings the work to the app. All others do it, each for a few
//! tools, in the words of `props` and `ids`. `brief` shortens the answers. `script` has two
//! tools that can do the same as all others together.

mod brief;
mod catalog;
mod charts;
mod check;
mod commit;
mod components;
mod export;
mod ids;
mod imports;
mod instances;
mod pages;
mod props;
mod prototype;
mod queue;
mod read;
mod scene;
mod screenshot;
mod script;
mod search;
mod server;
mod styles;
mod tokens;
mod tools;
mod variables;
mod write;

pub use queue::{Change, Design};
pub use server::{Server, new_token};
