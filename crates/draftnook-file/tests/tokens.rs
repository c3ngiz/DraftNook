//! The variables of the example file as design tokens, compared with saved files. After a
//! wanted change, run this with `UPDATE_REFERENCE=1` and look at the difference in git.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use draftnook_file::{export_tokens, open};

#[test]
fn marlow_as_tokens() {
    let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let document = open(&crate_folder.join("../../examples/marlow.dnk")).unwrap();
    let folder = crate_folder.join("tests/tokens");
    let files = export_tokens(&document);
    assert_eq!(files.len(), 4);
    for file in files {
        let path = folder.join(format!("{}.tokens.json", file.name));
        if std::env::var_os("UPDATE_REFERENCE").is_some() {
            fs::create_dir_all(&folder).unwrap();
            fs::write(&path, &file.text).unwrap();
        }
        // Git can change the line endings on Windows.
        let expected = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        assert_eq!(file.text, expected, "{}", file.name);
    }
}
