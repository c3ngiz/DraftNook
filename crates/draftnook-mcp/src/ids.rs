//! How agents name things: `12` is a layer, `p1` a page, `v3` a variable and `s4` a style.

use draftnook_doc::{NodeId, PageId, StyleId, VariableId};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// IDs are numbers in a file. As text, no program rounds the large ones of layers that
/// belong to an instance.
fn write(prefix: &str, id: impl Serialize) -> String {
    let number = serde_json::to_string(&id).unwrap_or_default();
    format!("{prefix}{number}")
}

fn read<T: DeserializeOwned>(prefix: &str, id: &str) -> Option<T> {
    serde_json::from_str(id.strip_prefix(prefix)?).ok()
}

pub(crate) fn layer(id: NodeId) -> String {
    write("", id)
}

/// How much larger the second ID is.
pub(crate) fn distance(from: NodeId, to: NodeId) -> Option<i64> {
    let [from, to] = [from, to].map(|id| layer(id).parse::<i64>().ok());
    to?.checked_sub(from?)
}

pub(crate) fn page(id: PageId) -> String {
    write("p", id)
}

pub(crate) fn variable(id: VariableId) -> String {
    write("v", id)
}

pub(crate) fn style(id: StyleId) -> String {
    write("s", id)
}

pub(crate) fn read_style(id: &str) -> Option<StyleId> {
    read("s", id)
}

pub(crate) fn read_layer(id: &str) -> Option<NodeId> {
    read("", id)
}

pub(crate) fn read_variable(id: &str) -> Option<VariableId> {
    read("v", id)
}

pub(crate) fn read_page(id: &str) -> Option<PageId> {
    read("p", id)
}
