//! The managed library: files, search, trash and shared libraries.
//!
//! The folders on the disk are the truth. There is no database that could contradict them.

mod actions;
mod index;
mod names;
mod scan;
mod shared;
#[cfg(test)]
mod testing;
mod trash;

pub use actions::{LibraryError, create_folder, duplicate, move_into, rename};
pub use index::{Index, matches};
pub use names::free_path;
pub use scan::{Entry, Listing, name, scan};
pub use shared::{Change, available, differences, load, publish, snapshot};
pub use trash::{Trashed, delete_forever, discard, restore, trash};
