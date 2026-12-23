//! The local MCP server for AI agents and scripts.
//!
//! It runs in its own thread, but never touches the document. Each tool puts its work into
//! a queue, and the app does it between two frames.

mod ids;
mod props;
mod queue;
mod read;
mod screenshot;
mod server;
mod system;
mod tools;
mod write;

pub use queue::{Change, Design};
pub use server::{Server, new_token};
