use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Selectable, button::Button, button::ButtonVariants};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AppContext, Context, Entity, FontWeight, Role, TestSupportExt, Window, div, px, rgb,
};
use loregalia_core::{Database, keys, settings};

use super::metadata_view::{default_details, default_search};
use super::{Screen, Shell};
use crate::startup::StorageState;
use crate::theme::Palette;

const REMOVE_KEYS: &str = "Remove the saved keys?";

pub(super) struct KeyInputs {
    tmdb: Entity<InputState>,
    igdb_client_id: Entity<InputState>,
    igdb_client_secret: Entity<InputState>,
}

impl KeyInputs {
    fn filled(keys: &keys::ApiKeys, window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let mut input = |value: &Option<String>, secret: bool| {
            let value = value.clone().unwrap_or_default();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(secret)
                    .default_value(value)
            })
        };

        Self {
            tmdb: input(&keys.tmdb_token, true),
            igdb_client_id: input(&keys.igdb_client_id, false),
            igdb_client_secret: input(&keys.igdb_client_secret, true),
        }
    }
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

impl Shell {
    pub(super) fn begin_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Screen::Settings);
        self.settings_error = None;
        self.forget_update_status();
        if !matches!(self.transfer, Some(super::TransferStatus::Working(_))) {
            self.transfer = None;
        }
        self.keys_saved = None;
        self.confirm_remove_keys = false;
        self.key_inputs = Some(KeyInputs::filled(&self.api_keys, window, cx));
        cx.notify();
    }

    pub(super) fn save_keys(&mut self, cx: &mut Context<Self>) {
        let keys = {
            let Some(inputs) = &self.key_inputs else {
                return;
            };
            keys::ApiKeys {
                tmdb_token: non_empty(inputs.tmdb.read(cx).value().trim()),
                igdb_client_id: non_empty(inputs.igdb_client_id.read(cx).value().trim()),
                igdb_client_secret: non_empty(inputs.igdb_client_secret.read(cx).value().trim()),
            }
        };
        self.persist_keys(keys, "Keys saved", cx);
    }

    fn ask_to_remove_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keys_saved = None;
        self.confirm_remove_keys = true;
        self.confirm_focus.focus(window, cx);
        cx.notify();
    }

    fn keep_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_remove_keys = false;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(super) fn remove_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_remove_keys = false;
        self.focus_handle.focus(window, cx);
        let none = keys::ApiKeys::default();
        self.key_inputs = Some(KeyInputs::filled(&none, window, cx));
        self.persist_keys(none, "Keys removed", cx);
    }

    fn persist_keys(&mut self, keys: keys::ApiKeys, done: &'static str, cx: &mut Context<Self>) {
        self.keys_saved = None;
        let saved = keys.clone();
        let secrets = self.secrets.clone();
        let removing = keys == keys::ApiKeys::default();
        let keep_unread = self.keys_unread.is_some() && !removing;
        let save = async move {
            if keep_unread {
                keys.save_filled(secrets.as_ref())
            } else {
                keys.save(secrets.as_ref())
            }
        };

        self.queued(cx, save, move |this, result, cx| {
            match result {
                Ok(()) => {
                    this.api_keys = saved;
                    this.keys_unread = None;
                    this.apply_keys();
                    this.settings_error = None;
                    this.keys_saved = Some(done);
                }
                Err(error) => {
                    let message = format!("Could not save the keys: {error}");
                    this.record(&message, cx);
                    this.settings_error = Some(message);
                }
            }
            cx.notify();
        });

        cx.notify();
    }

    fn apply_keys(&mut self) {
        let keys = self.api_keys.clone();
        self.metadata_search = default_search(keys.clone());
        self.metadata_details = default_details(keys);
    }

    fn keys_section(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut section = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Metadata keys"),
            )
            .child(
                div()
                    .max_w(px(520.0))
                    .text_sm()
                    .text_color(rgb(palette.muted))
                    .child(
                        "Enter your own keys to call each source directly and skip the Loregalia \
                         service. IGDB needs both a client ID and a secret. Leave fields empty to \
                         use the service. Keys are kept in Windows Credential Manager, not in a \
                         file.",
                    ),
            );

        if let Some(reason) = &self.keys_unread {
            section = section.child(Self::field_message(
                "keys-unread",
                format!(
                    "The saved keys could not be read: {reason}. Saving here adds to them and \
                     removes none."
                ),
                palette,
            ));
        }
        if let Some(inputs) = &self.key_inputs {
            section = section
                .child(Self::labelled(
                    "TMDB API key",
                    Input::new(&inputs.tmdb)
                        .id("tmdb-key-input")
                        .aria_label("TMDB API key")
                        .mask_toggle(),
                    palette,
                ))
                .child(Self::labelled(
                    "IGDB client ID",
                    Input::new(&inputs.igdb_client_id)
                        .id("igdb-client-id-input")
                        .aria_label("IGDB Client ID"),
                    palette,
                ))
                .child(Self::labelled(
                    "IGDB client secret",
                    Input::new(&inputs.igdb_client_secret)
                        .id("igdb-client-secret-input")
                        .aria_label("IGDB Client Secret")
                        .mask_toggle(),
                    palette,
                ))
                .child(self.key_actions(cx))
                .children(self.keys_saved.map(|message| {
                    div()
                        .id("keys-message")
                        .role(Role::Status)
                        .test_support()
                        .aria_label(message)
                        .text_xs()
                        .text_color(rgb(palette.status_done))
                        .child(message)
                }));
        }

        section.into_any_element()
    }

    fn key_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.confirm_remove_keys {
            return div()
                .id("remove-keys-confirmation")
                .role(Role::Alert)
                .test_support()
                .aria_label(REMOVE_KEYS)
                .flex()
                .items_center()
                .gap_2()
                .child(REMOVE_KEYS)
                .child(
                    Button::new("cancel-remove-keys")
                        .label("Cancel")
                        .track_focus(&self.confirm_focus)
                        .on_click(cx.listener(|this, _, window, cx| this.keep_keys(window, cx))),
                )
                .child(
                    Button::new("confirm-remove-keys")
                        .label("Remove")
                        .danger()
                        .on_click(cx.listener(|this, _, window, cx| this.remove_keys(window, cx))),
                )
                .into_any_element();
        }

        div()
            .flex()
            .gap_2()
            .child(
                Button::new("save-keys")
                    .label("Save keys")
                    .on_click(cx.listener(|this, _, _, cx| this.save_keys(cx))),
            )
            .when(self.api_keys != keys::ApiKeys::default(), |actions| {
                actions.child(Button::new("remove-keys").label("Remove").on_click(
                    cx.listener(|this, _, window, cx| this.ask_to_remove_keys(window, cx)),
                ))
            })
            .into_any_element()
    }

    pub(super) fn set_theme(&mut self, theme: settings::Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        crate::theme::apply_choice(theme, cx);
        self.settings_error = None;

        let StorageState::Ready(path) = self.storage.clone() else {
            self.settings_error = Some("Settings need a working database.".to_owned());
            cx.notify();
            return;
        };

        self.queued(
            cx,
            async move { settings::set_theme(&Database::open(path)?, theme) },
            |this, result, cx| {
                if let Err(error) = result {
                    let message = format!("Could not save the theme: {error}");
                    this.record(&message, cx);
                    this.settings_error = Some(message);
                }
                cx.notify();
            },
        );

        cx.notify();
    }

    pub(super) fn settings_element(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("settings-screen")
            .role(Role::Region)
            .test_support()
            .aria_label(format!("Settings, {} theme", self.theme.label()))
            .flex()
            .flex_col()
            .gap_6()
            .w_full()
            .h_full()
            .max_w(px(640.0))
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Settings"),
            )
            .children(self.settings_error.as_ref().map(|message| {
                div()
                    .id("settings-error")
                    .role(Role::Alert)
                    .test_support()
                    .aria_label(message.clone())
                    .text_color(rgb(palette.danger))
                    .text_xs()
                    .child(message.clone())
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Theme"),
                    )
                    .child(
                        div()
                            .max_w(px(520.0))
                            .text_sm()
                            .text_color(rgb(palette.muted))
                            .child("Follow the system theme, or keep a fixed one."),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .children(settings::Theme::ALL.map(|theme| {
                                Button::new(format!("theme-{}", theme.key()))
                                    .label(theme.label())
                                    .selected(self.theme == theme)
                                    .toggled(self.theme == theme)
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            this.set_theme(theme, cx)
                                        }),
                                    )
                            })),
                    ),
            )
            .child(self.export_section(palette, cx))
            .child(self.keys_section(palette, cx))
            .child(self.updates_section(palette, cx))
            .into_any_element()
    }
}
