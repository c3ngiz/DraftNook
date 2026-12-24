//! Creating, naming, ordering and deleting pages.

use draftnook_doc::{Op, Page, PageProp, Parent};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::Value;

use crate::props::read_color;
use crate::queue::Design;
use crate::read::{find_page, page, pages};
use crate::system::is_name;
use crate::write::{check_has_pages, commit};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreatePage {
    name: String,
    /// After how many other pages it goes. Without it, it comes last.
    index: Option<usize>,
}

/// The user stays on their page.
pub(crate) fn create(design: &mut Design, new: &CreatePage) -> Result<Value, String> {
    check_has_pages(design)?;
    check_name(&new.name)?;
    let count = design.editor.document().pages().len();
    let index = new.index.unwrap_or(count);
    if index > count {
        return Err(format!("index: there are only {count} pages"));
    }
    let id = design.editor.reserve_page_id();
    let page_op = Op::InsertPage {
        page: Page::new(id, new.name.trim()),
        index,
    };
    commit(design, vec![page_op], "Created a page".to_owned(), &[])?;
    Ok(page(design, id))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct UpdatePage {
    id: String,
    name: Option<String>,
    /// The new place among all pages, counted from 0.
    index: Option<usize>,
    /// The color behind the layers: `#RRGGBB` or the ID of a color variable.
    background: Option<String>,
}

pub(crate) fn update(design: &mut Design, new: &UpdatePage) -> Result<Value, String> {
    let id = find_page(design, &new.id)?;
    let document = design.editor.document();
    let mut ops = vec![];
    let set = |prop| Op::SetPage { page: id, prop };
    if let Some(name) = &new.name {
        check_name(name)?;
        ops.push(set(PageProp::Name(name.trim().to_owned())));
    }
    if let Some(color) = &new.background {
        let color = read_color(document, "background", color)?;
        let color = color.ok_or("background: a page needs a color")?;
        ops.push(set(PageProp::Background(color)));
    }
    if let Some(index) = new.index {
        let count = document.pages().len();
        if index >= count {
            return Err(format!("index: there are only {count} pages"));
        }
        ops.push(Op::MovePage { page: id, index });
    }
    commit(design, ops, "Changed a page".to_owned(), &[])?;
    Ok(pages(design))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct DeletePage {
    id: String,
}

pub(crate) fn delete(design: &mut Design, old: &DeletePage) -> Result<Value, String> {
    let id = find_page(design, &old.id)?;
    let document = design.editor.document();
    if document.pages().len() == 1 {
        return Err("id: the last page has to stay".to_owned());
    }
    let layers = document.children(Parent::Page(id)).unwrap_or_default();
    let mut ops: Vec<_> = layers.iter().map(|id| Op::Remove { node: *id }).collect();
    ops.push(Op::RemovePage { page: id });
    commit(design, ops, "Deleted a page".to_owned(), &[])?;
    Ok(pages(design))
}

fn check_name(name: &str) -> Result<(), String> {
    match is_name(name) {
        true => Ok(()),
        false => Err("name: needs 1 to 200 letters".to_owned()),
    }
}
