//! Notes for developers, and frames that are ready for them.

use draftnook_doc::{
    Annotation, Document, Node, NodeId, NodeKind, Op, PageId, Parent, Prop, Ready,
};
use sha2::{Digest, Sha256};

use crate::Editor;

#[derive(Debug, Clone, PartialEq)]
pub struct ReadyFrame {
    pub node: NodeId,
    pub page: PageId,
    /// In seconds since 1970.
    pub since: u64,
    pub changed: bool,
}

impl Editor {
    /// Works in dev mode, too, where nothing else can be changed.
    pub fn annotate(&mut self, node: NodeId, notes: Vec<Annotation>) {
        self.hand_off(node, Prop::Annotations(notes));
    }

    /// The layers with notes on the shown page. Their numbers are their places in this list,
    /// from the first one on.
    pub fn annotated(&self) -> Vec<NodeId> {
        let mut found = vec![];
        if let Some(page) = self.document().page(self.page()) {
            for id in &page.children {
                walk(self.document(), *id, &mut |id, node| {
                    // The notes of a component belong to that, and not to every instance.
                    if !node.annotations.is_empty() && !self.document().is_inside_instance(id) {
                        found.push(id);
                    }
                });
            }
        }
        found
    }

    /// Only for frames that are not inside of another one.
    pub fn can_be_ready(&self, id: NodeId) -> bool {
        let Some(node) = self.source().node(id) else {
            return false;
        };
        let is_outside = match node.parent {
            Parent::Page(_) => true,
            Parent::Node(parent) => {
                let parent = self.source().node(parent);
                parent.is_some_and(|parent| parent.kind == NodeKind::Section)
            }
        };
        is_outside && matches!(node.kind, NodeKind::Frame { .. })
    }

    /// `since` is in seconds since 1970, and `None` takes the status away.
    pub fn mark_ready(&mut self, frame: NodeId, since: Option<u64>) {
        let ready = since.map(|since| Ready {
            since,
            fingerprint: fingerprint(self.document(), frame),
        });
        self.hand_off(frame, Prop::Ready(ready));
    }

    /// All ready frames of the document, page by page.
    pub fn ready_frames(&mut self) -> &[ReadyFrame] {
        let position = self.position();
        if self.ready.0 != Some(position) {
            self.ready = (Some(position), self.find_ready());
        }
        &self.ready.1
    }

    fn find_ready(&self) -> Vec<ReadyFrame> {
        let document = self.document();
        let mut found = vec![];
        for page in document.pages() {
            for id in &page.children {
                walk(document, *id, &mut |id, node| {
                    if let Some(ready) = node.ready.as_ref().filter(|_| self.can_be_ready(id)) {
                        found.push(ReadyFrame {
                            node: id,
                            page: page.id,
                            since: ready.since,
                            changed: ready.fingerprint != fingerprint(document, id),
                        });
                    }
                });
            }
        }
        found
    }

    fn hand_off(&mut self, node: NodeId, prop: Prop) {
        let result = self.try_commit(vec![Op::Set { node, prop }]);
        debug_assert!(result.is_ok(), "{result:?}");
    }
}

fn walk(document: &Document, id: NodeId, visit: &mut impl FnMut(NodeId, &Node)) {
    let Some(node) = document.node(id) else {
        return;
    };
    visit(id, node);
    for child in &node.children {
        walk(document, *child, visit);
    }
}

/// Differs as soon as anything in the frame does, except where it lies on the page. The
/// document has its instances filled in, so a change of a component counts as well.
fn fingerprint(document: &Document, frame: NodeId) -> String {
    let mut hash = Sha256::new();
    walk(document, frame, &mut |id, node| {
        let mut node = node.clone();
        if id == frame {
            node.transform.position = Default::default();
        }
        node.annotations = vec![];
        node.notes = String::new();
        node.ready = None;
        node.exports = vec![];
        node.guides = vec![];
        node.ruler_lines = Default::default();
        node.locked = false;
        // A layer can always be written as text, or saving would not work either.
        let bytes = serde_json::to_vec(&node).unwrap_or_default();
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    });
    let digest = hash.finalize();
    // Half of it is more than enough to tell versions of a frame apart.
    digest
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::home_screens;
    use draftnook_doc::kurbo::{Size, Vec2};

    #[test]
    fn only_the_content_of_a_ready_frame_counts() {
        let mut editor = Editor::new(home_screens(2, |_| Size::new(40.0, 10.0)));
        let frames = editor.source().pages()[0].children.clone();
        let [frame, other] = frames[..] else {
            panic!("the sample has changed")
        };
        editor.run(Command::DevMode);
        editor.mark_ready(frame, Some(5));
        let before = editor.ready_frames().to_vec();
        assert_eq!(before.len(), 1);
        assert_eq!((before[0].node, before[0].since), (frame, 5));
        assert!(!before[0].changed);
        editor.run(Command::DevMode);

        editor.select(frame);
        editor.nudge(Vec2::new(30.0, 0.0));
        editor.annotate(frame, vec![Annotation::default()]);
        editor.set_locked(&[frame], true);
        editor.set_locked(&[frame], false);
        editor.set_visible(&[other], false);
        assert_eq!(editor.ready_frames(), before);

        let inside = editor.source().node(frame).unwrap().children[0];
        editor.set_visible(&[inside], false);
        assert!(editor.ready_frames()[0].changed);
        editor.run(Command::Undo);
        assert_eq!(editor.ready_frames(), before);

        editor.mark_ready(frame, None);
        assert_eq!(editor.ready_frames(), []);
    }

    #[test]
    fn notes_can_be_written_in_dev_mode() {
        let mut editor = Editor::new(home_screens(1, |_| Size::new(40.0, 10.0)));
        let frame = editor.source().pages()[0].children[0];
        let inside = editor.source().node(frame).unwrap().children[0];
        editor.run(Command::DevMode);
        for node in [inside, frame] {
            let note = Annotation {
                text: "Scrolls".to_owned(),
                ..Annotation::default()
            };
            editor.annotate(node, vec![note]);
        }
        assert_eq!(editor.annotated(), [frame, inside]);
    }
}
