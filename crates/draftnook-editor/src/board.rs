//! What is different on a whiteboard.

use draftnook_doc::DocumentKind;

use crate::Command;

impl Command {
    /// Whether it exists in this kind of document. Menus leave out all others.
    pub fn works_on(self, kind: DocumentKind) -> bool {
        let is_for_design = matches!(
            self,
            Self::Variables
                | Self::Present
                | Self::DevMode
                | Self::ExportPdf
                | Self::CopyAsCss
                | Self::WrapInFrame
                | Self::Union
                | Self::Subtract
                | Self::Intersect
                | Self::Exclude
                | Self::ToggleMask
                | Self::Flatten
                | Self::OutlineStrokes
                | Self::ConvertText
                | Self::JoinPoints
                | Self::AddAutoLayout
                | Self::RemoveAutoLayout
                | Self::CreateComponent
                | Self::CombineVariants
                | Self::GoToComponent
                | Self::ResetInstance
                | Self::DetachInstance
                | Self::RestoreComponent
                | Self::FillWithPattern
                | Self::SelectSameStyle
                | Self::SelectSameComponent
                | Self::ScaleTool
                | Self::FrameTool
                | Self::PenTool
                | Self::PencilTool
                | Self::BucketTool
                | Self::LineTool
                | Self::ArrowTool
                | Self::StarTool
        );
        match kind {
            DocumentKind::Design => true,
            DocumentKind::Board => !is_for_design,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Editor, Tool};
    use draftnook_doc::Document;

    #[test]
    fn tools_follow_from_the_kind_of_document() {
        let mut board = Editor::new(Document::of_kind(DocumentKind::Board));
        board.run(Command::FrameTool);
        assert_eq!(board.tool, Tool::Move);
        board.run(Command::SectionTool);
        assert_eq!(board.tool, Tool::Section);
    }
}
