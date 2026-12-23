use draftnook_doc::{Gradient, Node, Paint};

use crate::Editor;

/// A stop of a gradient of the selected layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopPlace {
    pub is_stroke: bool,
    /// The place of the gradient in the list of fills or strokes.
    pub index: usize,
    pub stop: usize,
}

impl StopPlace {
    pub fn gradient(self, node: &Node) -> Option<&Gradient> {
        let fill = match self.is_stroke {
            true => &node.strokes.get(self.index)?.fill,
            false => node.fills.get(self.index)?,
        };
        match &fill.paint {
            Paint::Gradient(gradient) => Some(gradient),
            _ => None,
        }
    }
}

impl Editor {
    /// The stop that was chosen last, if the selected layer still has it.
    pub fn stop_place(&self) -> Option<StopPlace> {
        let place = self.stop_place?;
        let node = self.shown().node(*self.selection.first()?)?;
        let count = place.gradient(node)?.stops.len();
        (place.stop < count).then_some(place)
    }

    pub fn choose_stop(&mut self, place: StopPlace) {
        self.stop_place = Some(place);
    }
}
