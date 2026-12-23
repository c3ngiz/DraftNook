//! The managed library: files, search, trash and shared libraries.
//!
//! The folders on the disk are the truth. There is no database that could contradict them.

mod actions;
mod names;
mod scan;
#[cfg(test)]
mod testing;

pub use actions::{LibraryError, create_folder, duplicate, move_into, rename};
pub use names::free_path;
pub use scan::{Entry, Listing, name, scan};
