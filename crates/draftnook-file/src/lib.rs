//! Reads and writes .dnk files, including upgrades and recovery.
//!
//! `archive` is the format itself, `disk` saves it safely, `lock` and `recovery` protect open
//! work, and `tokens` exchanges variables with other programs.

mod archive;
mod compress;
mod disk;
mod error;
mod lock;
mod recovery;
mod tokens;

pub use archive::{read, write};
pub use disk::{
    Stamp, library_info, open, open_library, preview, save, save_copy, save_json, save_library,
    stamp,
};
pub use error::FileError;
pub use lock::{InUse, Lock, is_in_use};
pub use recovery::{Leftover, Recovery};
pub use tokens::{TokenError, TokenFile, TokenImport, export_tokens, import_tokens};
