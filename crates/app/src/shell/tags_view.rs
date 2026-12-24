use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Disableable, Selectable, button::Button, button::ButtonVariants};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AppContext, Context, Entity, Focusable, Role, TestSupportExt, Window, div, px, rgb,
};
use loregalia_core::{Database, library, tags};

use super::drafts::Draft;
use super::widgets::FORM_WIDTH;
use super::{Shell, load};
use crate::startup::StorageState;
use crate::theme::Palette;

const TAGS_MAX_HEIGHT: f32 = 240.0;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum TagTarget {
    Item(String),
    List(String),
}

pub(super) struct TagEditor {
    pub(super) target: TagTarget,
    pub(super) input: Entity<InputState>,
}

pub(super) struct TagRename {
    pub(super) id: String,
    pub(super) input: Entity<InputState>,
}

impl Shell {
    pub(super) fn toggle_tag_editor(
        &mut self,
        target: TagTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same = self
            .tag_editor
            .as_ref()
            .is_some_and(|editor| editor.target == target);
        self.close_inline_panels();
        if same {
            cx.notify();
            return;
        }

        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find or add a tag"));
        let focus = input.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        Self::submit_on_enter(&input, window, cx, |this, window, cx| {
            this.save_tag(window, cx)
        });

        self.tag_editor = Some(TagEditor { target, input });
        cx.notify();
    }

    pub(super) fn save_tag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.tag_editor else {
            return;
        };
        let name = editor.input.read(cx).value().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let target = editor.target.clone();
        let input = editor.input.clone();
        let StorageState::Ready(path) = self.storage.clone() else {
            return;
        };

        input.update(cx, |input, cx| input.set_value("", window, cx));

        self.reload_after(cx, async move {
            let database = Database::open(path)?;
            let tag = tags::create(&database, &name)?;
            match target {
                TagTarget::Item(item_id) => {
                    tags::attach_to_item(&database, &item_id, &tag.id)?;
                }
                TagTarget::List(list_id) => {
                    tags::attach_to_list(&database, &list_id, &tag.id)?;
                }
            }
            load(&database)
        });
    }

    pub(super) fn toggle_tag(&mut self, target: TagTarget, tag_id: String, cx: &mut Context<Self>) {
        let attached = self.tag_is_attached(&target, &tag_id);
        let StorageState::Ready(path) = self.storage.clone() else {
            return;
        };

        self.reload_after(cx, async move {
            let database = Database::open(path)?;
            match (&target, attached) {
                (TagTarget::Item(item_id), true) => {
                    tags::detach_from_item(&database, item_id, &tag_id)?;
                }
                (TagTarget::Item(item_id), false) => {
                    tags::attach_to_item(&database, item_id, &tag_id)?;
                }
                (TagTarget::List(list_id), true) => {
                    tags::detach_from_list(&database, list_id, &tag_id)?;
                }
                (TagTarget::List(list_id), false) => {
                    tags::attach_to_list(&database, list_id, &tag_id)?;
                }
            }
            load(&database)
        });
    }

    pub(super) fn begin_rename_tag(
        &mut self,
        tag: &tags::Tag,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx).default_value(tag.name.clone());
            input.select_all(window, cx);
            input
        });
        let focus = input.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        Self::submit_on_enter(&input, window, cx, |this, _, cx| this.save_tag_rename(cx));

        self.confirm_delete_tag = None;
        self.renaming_tag = Some(TagRename {
            id: tag.id.clone(),
            input,
        });
        cx.notify();
    }

    pub(super) fn save_tag_rename(&mut self, cx: &mut Context<Self>) {
        let Some(rename) = self.renaming_tag.take() else {
            return;
        };
        let name = rename.input.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.renaming_tag = Some(rename);
            return;
        }
        if self.tag_name_taken(&rename.id, &name) {
            self.renaming_tag = Some(rename);
            return;
        }
        let StorageState::Ready(path) = self.storage.clone() else {
            return;
        };
        let id = rename.id.clone();

        self.save_draft(Draft::Tag(rename), cx, async move {
            let database = Database::open(path)?;
            tags::rename(&database, &id, &name)?;
            load(&database)
        });
    }

    fn tag_name_taken(&self, id: &str, name: &str) -> bool {
        self.tags
            .iter()
            .any(|tag| tag.id != id && tag.name.eq_ignore_ascii_case(name))
    }

    pub(super) fn cancel_tag_rename(&mut self, cx: &mut Context<Self>) {
        self.renaming_tag = None;
        cx.notify();
    }

    pub(super) fn begin_delete_tag(&mut self, tag_id: String, cx: &mut Context<Self>) {
        self.renaming_tag = None;
        self.confirm_delete_tag = Some(tag_id);
        cx.notify();
    }

    pub(super) fn cancel_delete_tag(&mut self, cx: &mut Context<Self>) {
        self.confirm_delete_tag = None;
        cx.notify();
    }

    pub(super) fn delete_tag(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.confirm_delete_tag.take() else {
            return;
        };
        let StorageState::Ready(path) = self.storage.clone() else {
            return;
        };

        self.reload_after(cx, async move {
            let database = Database::open(path)?;
            tags::delete(&database, &id)?;
            load(&database)
        });
    }

    pub(super) fn tag_is_attached(&self, target: &TagTarget, tag_id: &str) -> bool {
        match target {
            TagTarget::Item(id) => self
                .item_tags
                .iter()
                .any(|link| &link.owner_id == id && link.tag_id == tag_id),
            TagTarget::List(id) => self
                .list_tags
                .iter()
                .any(|link| &link.owner_id == id && link.tag_id == tag_id),
        }
    }

    pub(super) fn close_tag_panels(&mut self) {
        self.renaming_tag = None;
        self.confirm_delete_tag = None;
    }

    pub(super) fn tags_button(target: TagTarget, id: String, cx: &mut Context<Self>) -> Button {
        Button::new(id)
            .ghost()
            .icon(IconName::Tag)
            .tooltip("Tags")
            .accessibility_label("Tags")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_tag_editor(target.clone(), window, cx)
            }))
    }

    pub(super) fn tag_row(
        &self,
        tag: &tags::Tag,
        target: &TagTarget,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(rename) = &self.renaming_tag
            && rename.id == tag.id
        {
            let name = rename.input.read(cx).value().trim().to_owned();
            let taken = self.tag_name_taken(&rename.id, &name);

            return div()
                .id(format!("tag-row-{}", tag.id))
                .test_support()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Input::new(&rename.input)
                                .id("tag-rename-input")
                                .aria_label("Tag name"),
                        )
                        .child(
                            Button::new("save-tag-rename")
                                .label("Save")
                                .disabled(name.is_empty() || taken)
                                .on_click(cx.listener(|this, _, _, cx| this.save_tag_rename(cx))),
                        )
                        .child(
                            Button::new("cancel-tag-rename")
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_tag_rename(cx))),
                        ),
                )
                .when(taken, |row| {
                    row.child(Self::field_message(
                        "tag-name-taken",
                        format!("Another tag is already called \"{name}\""),
                        palette,
                    ))
                })
                .into_any_element();
        }

        if self.confirm_delete_tag.as_deref() == Some(tag.id.as_str()) {
            let message = format!("Delete tag \"{}\"?", tag.name);

            return div()
                .id("tag-delete-confirmation")
                .role(Role::Alert)
                .test_support()
                .aria_label(message.clone())
                .flex()
                .items_center()
                .gap_2()
                .child(message)
                .child(
                    Button::new("cancel-tag-delete")
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_delete_tag(cx))),
                )
                .child(
                    Button::new("confirm-tag-delete")
                        .label("Delete")
                        .danger()
                        .on_click(cx.listener(|this, _, _, cx| this.delete_tag(cx))),
                )
                .into_any_element();
        }

        let target = target.clone();
        let tag_id = tag.id.clone();
        let attached = self.tag_is_attached(&target, &tag.id);
        let rename_target = tag.clone();
        let delete_id = tag.id.clone();

        div()
            .id(format!("tag-row-{}", tag.id))
            .test_support()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div().flex_1().min_w_0().child(
                    Button::new(format!("tag-toggle-{}", tag.id))
                        .ghost()
                        .w_full()
                        .justify_start()
                        .accessibility_label(tag.name.clone())
                        .selected(attached)
                        .toggled(attached)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_tag(target.clone(), tag_id.clone(), cx)
                        }))
                        .child(Self::checked_label(&tag.name, attached, palette)),
                ),
            )
            .child(
                Button::new(format!("rename-tag-{}", tag.id))
                    .ghost()
                    .text_color(rgb(palette.muted))
                    .icon(IconName::Pencil)
                    .tooltip("Rename tag")
                    .accessibility_label("Rename tag")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.begin_rename_tag(&rename_target, window, cx)
                    })),
            )
            .child(
                Button::new(format!("delete-tag-{}", tag.id))
                    .ghost()
                    .text_color(rgb(palette.muted))
                    .icon(IconName::Trash)
                    .tooltip("Delete tag")
                    .accessibility_label("Delete tag")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.begin_delete_tag(delete_id.clone(), cx)
                    })),
            )
            .into_any_element()
    }

    pub(super) fn tag_picker_element(
        &self,
        editor: &TagEditor,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let target = editor.target.clone();
        let typed = editor.input.read(cx).value().trim().to_owned();
        let matching: Vec<&tags::Tag> = self
            .tags
            .iter()
            .filter(|tag| library::matches_text(&tag.name, &typed))
            .collect();

        div()
            .id("tag-picker")
            .test_support()
            .flex()
            .flex_col()
            .gap_2()
            .max_w(px(FORM_WIDTH))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Input::new(&editor.input)
                            .id("tag-name-input")
                            .aria_label("Find or add a tag"),
                    )
                    .child(
                        Button::new("save-tag")
                            .label("Add")
                            .disabled(typed.is_empty())
                            .on_click(cx.listener(|this, _, window, cx| this.save_tag(window, cx))),
                    ),
            )
            .when(!matching.is_empty(), |picker| {
                picker.child(
                    div()
                        .id("tag-list")
                        .test_support()
                        .max_h(px(TAGS_MAX_HEIGHT))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .p_1()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(rgb(palette.line))
                        .children(
                            matching
                                .into_iter()
                                .map(|tag| self.tag_row(tag, &target, palette, cx)),
                        ),
                )
            })
            .into_any_element()
    }
}
