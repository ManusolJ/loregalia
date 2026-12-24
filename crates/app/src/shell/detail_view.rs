use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Selectable, Sizable, button::Button, button::ButtonVariants};
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, Role, TestSupportExt, Window, div,
    ease_out_quint, px, rgb,
};
use loregalia_core::{dates, details, items, media::MediaKind, providers::Source, text, upcoming};

use super::Shell;
use super::lists_view::Direction;
use super::tags_view::TagTarget;
use super::widgets::{Cover, TILE_COVER_WIDTH};
use crate::theme::{DISPLAY_FONT, Palette};

pub(super) const DETAIL_WIDTH: f32 = 360.0;
pub(super) const DOCKED_FROM: f32 = 1280.0;
const DRAWER_SLIDE: f32 = 24.0;
const FACT_LABEL_WIDTH: f32 = 72.0;
const SYNOPSIS_PREVIEW: usize = 280;
pub(super) const TVMAZE_LICENSE: &str = "https://creativecommons.org/licenses/by-sa/4.0/";
const DRAWER_MILLISECONDS: u64 = 180;

impl Shell {
    pub(super) fn open_detail(&mut self, id: String, cx: &mut Context<Self>) {
        if self.detail.as_deref() != Some(id.as_str()) {
            self.close_inline_panels();
            self.synopsis_open = false;
            self.season_fetch = None;
            self.panel.to_top();
        }
        self.detail = Some(id);
        cx.notify();
    }

    pub(super) fn close_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_inline_panels();
        if let Some(id) = self.detail.take() {
            self.focus_item(&id, window, cx);
        }
        cx.notify();
    }

    pub(super) fn detail_item(&self) -> Option<&items::Item> {
        let id = self.detail.as_deref()?;
        self.library.item(id)
    }

    pub(super) fn detail_element(
        &self,
        item: &items::Item,
        docked: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut sections = vec![
            Self::detail_hero(item, palette),
            self.detail_status(item, palette, cx),
        ];
        sections.extend(self.detail_synopsis(item, cx));
        sections.extend(self.detail_facts(item, palette));
        if item.media_kind == MediaKind::Show {
            sections.push(self.seasons_section(item, palette, cx));
        }
        sections.push(self.detail_tags(item, palette, cx));
        sections.push(self.detail_lists(item, palette, cx));
        sections.push(self.detail_actions(item, palette, cx));
        sections.extend(Self::detail_credit(item, palette));

        let panel = div()
            .id("detail-panel")
            .role(Role::Region)
            .test_support()
            .aria_label(format!("Details for {}", item.title))
            .track_focus(&self.detail_focus)
            .w(px(DETAIL_WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(palette.surface))
            .border_l_1()
            .border_color(rgb(palette.line))
            .focus_visible(|style| style.border_color(rgb(palette.accent)))
            .child(
                div().flex().justify_end().px_4().pt_3().child(
                    Button::new("detail-close")
                        .ghost()
                        .icon(IconName::Close)
                        .tooltip("Close details")
                        .accessibility_label("Close details")
                        .on_click(cx.listener(|this, _, window, cx| this.close_detail(window, cx))),
                ),
            )
            .child(
                div()
                    .id("detail-scroll")
                    .test_support()
                    .track_scroll(&self.panel.scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_6()
                    .pb_6()
                    .child(self.panel.column(sections, cx).gap_6()),
            );

        if docked {
            return panel.into_any_element();
        }

        div()
            .id("detail-drawer")
            .occlude()
            .absolute()
            .top_0()
            .right_0()
            .h_full()
            .shadow_lg()
            .child(panel)
            .with_animation(
                format!("detail-drawer-{}", item.id),
                Animation::new(Duration::from_millis(DRAWER_MILLISECONDS))
                    .with_easing(ease_out_quint()),
                |drawer, progress| {
                    drawer
                        .opacity(progress)
                        .right(px(-DRAWER_SLIDE * (1.0 - progress)))
                },
            )
            .into_any_element()
    }

    fn detail_hero(item: &items::Item, palette: &Palette) -> AnyElement {
        div()
            .flex()
            .items_end()
            .gap_4()
            .child(Self::cover_element(
                Cover::of("detail-cover", item, TILE_COVER_WIDTH),
                palette,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .min_w_0()
                    .child(
                        div()
                            .id("detail-title")
                            .test_support()
                            .aria_label(item.title.clone())
                            .font_family(DISPLAY_FONT)
                            .text_size(px(24.0))
                            .line_height(px(28.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(item.title.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(palette.muted))
                            .child(Self::item_metadata(item)),
                    )
                    .children(Self::finished_label(item).map(|finished| {
                        div()
                            .id("detail-finished")
                            .test_support()
                            .aria_label(finished.clone())
                            .text_sm()
                            .text_color(rgb(palette.muted))
                            .child(finished)
                    })),
            )
            .into_any_element()
    }

    fn detail_synopsis(&self, item: &items::Item, cx: &mut Context<Self>) -> Option<AnyElement> {
        let synopsis = item.details()?.synopsis.as_deref()?;
        let preview = text::preview(synopsis, SYNOPSIS_PREVIEW);
        let long = preview.is_some();
        let shown = preview
            .filter(|_| !self.synopsis_open)
            .unwrap_or_else(|| synopsis.to_owned());
        let label = if self.synopsis_open {
            "Show less"
        } else {
            "Show more"
        };

        Some(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap_1()
                .child(
                    div()
                        .id("detail-synopsis")
                        .test_support()
                        .aria_label(shown.clone())
                        .w_full()
                        .text_sm()
                        .line_height(px(22.0))
                        .child(shown),
                )
                .when(long, |section| {
                    section.child(
                        Button::new("toggle-synopsis")
                            .ghost()
                            .small()
                            .ml(px(-8.0))
                            .label(label)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.synopsis_open = !this.synopsis_open;
                                cx.notify();
                            })),
                    )
                })
                .into_any_element(),
        )
    }

    fn detail_facts(&self, item: &items::Item, palette: &Palette) -> Option<AnyElement> {
        let details = item.details()?;
        let today = self.today.as_str();
        let next_season = details
            .next_season
            .as_ref()
            .filter(|season| season.date.as_str() >= today)
            .and_then(|season| {
                let date = dates::short(&season.date)?;
                Some(format!("Season {} on {date}", season.number))
            });
        let released = upcoming::release_label(item, today);
        let joined = |values: &[String]| (!values.is_empty()).then(|| values.join(", "));
        let facts: Vec<(&'static str, &'static str, String)> = [
            ("length", "Length", details.length(item.media_kind)),
            (
                "creator",
                details::creator_label(item.media_kind),
                joined(&details.creators),
            ),
            ("genres", "Genres", joined(&details.genres)),
            ("released", "Released", released),
            ("next-season", "Coming", next_season),
        ]
        .into_iter()
        .filter_map(|(key, label, value)| Some((key, label, value?)))
        .collect();
        if facts.is_empty() {
            return None;
        }

        Some(
            div()
                .id("detail-facts")
                .role(Role::List)
                .test_support()
                .flex()
                .flex_col()
                .gap_2()
                .children(facts.into_iter().map(|(key, label, value)| {
                    div()
                        .flex()
                        .gap_3()
                        .child(
                            div()
                                .w(px(FACT_LABEL_WIDTH))
                                .flex_none()
                                .text_xs()
                                .line_height(px(20.0))
                                .text_color(rgb(palette.muted))
                                .child(label),
                        )
                        .child(
                            div()
                                .id(format!("detail-{key}"))
                                .role(Role::ListItem)
                                .test_support()
                                .aria_label(value.clone())
                                .flex_1()
                                .min_w_0()
                                .child(value),
                        )
                }))
                .into_any_element(),
        )
    }

    fn detail_credit(item: &items::Item, palette: &Palette) -> Option<AnyElement> {
        let source = item.source.as_deref().and_then(Source::from_key)?;
        let external_id = item.external_id.as_deref()?;

        Some(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .text_xs()
                .text_color(rgb(palette.muted))
                .child("Details from")
                .child(
                    div()
                        .id(format!("detail-source-{}", item.id))
                        .test_support()
                        .aria_label(source.page(external_id))
                        .child(
                            Self::web_link(
                                format!("detail-source-link-{}", item.id),
                                source.label(),
                                &source.page(external_id),
                            )
                            .xsmall(),
                        ),
                )
                .when(source == Source::TvMaze, |credit| {
                    credit.child("·").child(
                        div()
                            .id(format!("detail-license-{}", item.id))
                            .test_support()
                            .child(
                                Self::web_link(
                                    format!("detail-license-link-{}", item.id),
                                    "CC BY-SA 4.0",
                                    TVMAZE_LICENSE,
                                )
                                .xsmall(),
                            ),
                    )
                })
                .into_any_element(),
        )
    }

    fn detail_status(
        &self,
        item: &items::Item,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item_id = item.id.clone();

        div()
            .id(format!("status-picker-{}", item.id))
            .role(Role::RadioGroup)
            .test_support()
            .aria_label("Status")
            .flex()
            .gap_1()
            .p_1()
            .rounded(px(10.0))
            .bg(rgb(palette.sunken))
            .children(
                self.library
                    .statuses
                    .iter()
                    .filter(|status| status.media_kind == item.media_kind)
                    .map(|status| {
                        let item_id = item_id.clone();
                        let status_id = status.id.clone();
                        let current = status.id == item.status_id;
                        let color = if current {
                            Self::category_color(palette, status.category)
                        } else {
                            palette.muted
                        };

                        Button::new(format!("item-status-{}-{}", item.id, status.id))
                            .ghost()
                            .flex_1()
                            .h(px(52.0))
                            .px_1()
                            .role(Role::RadioButton)
                            .selected(current)
                            .toggled(current)
                            .accessibility_label(status.label.clone())
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Icon::new(Self::category_icon(status.category))
                                            .with_size(px(18.0))
                                            .text_color(rgb(color)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(if current {
                                                palette.content
                                            } else {
                                                palette.muted
                                            }))
                                            .child(status.label.clone()),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change_status(item_id.clone(), status_id.clone(), cx)
                            }))
                    }),
            )
            .into_any_element()
    }

    fn detail_tags(
        &self,
        item: &items::Item,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tag_picker = match &self.panels.tags {
            Some(editor) if matches!(&editor.target, TagTarget::Item(id) if id == &item.id) => {
                Some(self.tag_picker_element(editor, palette, cx))
            }
            _ => None,
        };
        let open = tag_picker.is_some();
        let target = TagTarget::Item(item.id.clone());

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Self::section_label("Tags", palette))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .children(
                        self.library
                            .tags_for(&self.library.item_tags, &item.id)
                            .into_iter()
                            .map(|tag| {
                                Self::tag_chip(
                                    format!("detail-tag-{}-{}", item.id, tag.id),
                                    tag,
                                    palette,
                                )
                            }),
                    )
                    .child(
                        Button::new(format!("item-tags-{}", item.id))
                            .ghost()
                            .small()
                            .icon(IconName::Tag)
                            .label("Edit tags")
                            .selected(open)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.toggle_tag_editor(target.clone(), window, cx)
                            })),
                    ),
            )
            .children(tag_picker)
            .into_any_element()
    }

    fn detail_lists(
        &self,
        item: &items::Item,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picker_id = item.id.clone();
        let picker = (self.panels.lists_of.as_deref() == Some(item.id.as_str()))
            .then(|| self.list_picker_element(item, palette, cx));
        let lists: Vec<_> = self
            .library
            .lists
            .iter()
            .filter(|list| {
                self.library.memberships.iter().any(|membership| {
                    membership.list_id == list.id && membership.item_id == item.id
                })
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Self::section_label("In lists", palette))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .children(lists.into_iter().map(|list| {
                        div()
                            .id(format!("detail-list-{}-{}", item.id, list.id))
                            .test_support()
                            .aria_label(list.name.clone())
                            .h(px(26.0))
                            .px_3()
                            .flex()
                            .items_center()
                            .rounded(px(13.0))
                            .border_1()
                            .border_color(rgb(palette.line))
                            .text_xs()
                            .child(list.name.clone())
                    }))
                    .child(
                        Button::new(format!("item-lists-{}", item.id))
                            .ghost()
                            .small()
                            .icon(IconName::ListPlus)
                            .label("Edit lists")
                            .selected(picker.is_some())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_list_picker(picker_id.clone(), cx)
                            })),
                    ),
            )
            .children(picker)
            .into_any_element()
    }

    fn detail_actions(
        &self,
        item: &items::Item,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let edit_id = item.id.clone();
        let delete_id = item.id.clone();
        let remove = self.selected.clone().filter(|list_id| {
            self.library
                .memberships
                .iter()
                .any(|membership| &membership.list_id == list_id && membership.item_id == item.id)
        });

        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new(format!("item-edit-{}", item.id))
                    .icon(IconName::Pencil)
                    .label("Edit")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.begin_edit_item(edit_id.clone(), window, cx)
                    })),
            )
            .children(
                remove
                    .clone()
                    .filter(|_| self.orders_by_hand())
                    .map(|list_id| {
                        let (to_top, to_bottom) = (item.id.clone(), item.id.clone());
                        let bottom_list = list_id.clone();
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new(format!("move-to-top-{}", item.id))
                                    .label("Move to top")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.move_to_end(Direction::Up, &list_id, &to_top, cx)
                                    })),
                            )
                            .child(
                                Button::new(format!("move-to-bottom-{}", item.id))
                                    .label("Move to bottom")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.move_to_end(
                                            Direction::Down,
                                            &bottom_list,
                                            &to_bottom,
                                            cx,
                                        )
                                    })),
                            )
                    }),
            )
            .children(remove.map(|list_id| {
                let item_id = item.id.clone();
                Button::new(format!("remove-from-list-{}", item.id))
                    .label("Remove from list")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.remove_from_list(list_id.clone(), item_id.clone(), cx)
                    }))
            }))
            .child(
                Button::new(format!("item-delete-{}", item.id))
                    .ghost()
                    .text_color(rgb(palette.danger))
                    .icon(IconName::Trash)
                    .label("Delete")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.begin_delete_item(delete_id.clone(), window, cx)
                    })),
            )
            .into_any_element()
    }
}
