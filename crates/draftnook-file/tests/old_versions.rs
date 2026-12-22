//! Files of every format version stay readable. Never change the files in `files`.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use draftnook_doc::sample;

#[test]
fn version_1_can_be_opened() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files/v1.dnk");
    let document = draftnook_file::open(&path).unwrap();
    assert_eq!(document.pages().len(), 1);
    assert_eq!(
        document.pages()[0].children,
        sample::cards(5).pages()[0].children
    );
}
