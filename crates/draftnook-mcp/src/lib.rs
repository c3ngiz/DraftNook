//! The local MCP server for AI agents and scripts.
//!
//! It runs in its own thread, but never touches the document. Each tool puts its work into
//! a queue, and the app does it between two frames.
//!
//! `server` checks who gets in, `tools` lists what agents can call, and `queue` brings the
//! work to the app. `read`, `write`, `system`, `styles`, `instances`, `imports`,
//! `export`, `prototype`, `pages` and `screenshot` do it, in the words of `props` and `ids`.

mod export;
mod ids;
mod imports;
mod instances;
mod pages;
mod props;
mod prototype;
mod queue;
mod read;
mod screenshot;
mod search;
mod server;
mod styles;
mod system;
mod tokens;
mod tools;
mod write;

pub use queue::{Change, Design};
pub use server::{Server, new_token};
