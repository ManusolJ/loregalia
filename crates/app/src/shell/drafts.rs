use gpui_kit::{Context, Focusable};

use super::items_view::ItemEditor;
use super::lists_view::Editor;
use super::tags_view::TagRename;
use super::{Screen, Shell};

pub(super) enum Draft {
    Item(ItemEditor),
    List(Editor),
    Tag(TagRename),
}

impl Shell {
    pub(super) fn give_back(&mut self, draft: Draft, cx: &mut Context<Self>) {
        let free = matches!(self.screen, Screen::Library | Screen::Pick) && !self.has_editor();
        let input = match &draft {
            Draft::Item(editor) => editor.title.clone(),
            Draft::List(Editor::Create(input) | Editor::Rename { input, .. }) => input.clone(),
            Draft::Tag(rename) => rename.input.clone(),
        };
        match draft {
            Draft::Item(editor) if free => self.item_editor = Some(editor),
            Draft::List(editor) if free => self.editor = Some(editor),
            Draft::Tag(rename) if self.tag_editor.is_some() && self.renaming_tag.is_none() => {
                self.renaming_tag = Some(rename);
            }
            _ => return,
        }
        self.refocus = Some(input.read(cx).focus_handle(cx));
    }
}
