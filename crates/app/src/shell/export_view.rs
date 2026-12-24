use std::path::PathBuf;

use gpui_kit::component::{Disableable, button::Button};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, Role, TestSupportExt, div, px, rgb};
use loregalia_core::{
    dates,
    export::{self, Format},
};

use super::Shell;
use crate::startup::StorageState;
use crate::theme::Palette;

const EXPORT_NOTE: &str = "A backup is a complete copy of your library. JSON and CSV hold your own \
     items, statuses, dates, tags and lists for use in other programs, without the covers and \
     synopses that belong to the sources. API keys are never included.";

const CHOOSING: &str = "Choose where to save it";

pub(super) enum TransferStatus {
    Working(&'static str),
    Done(String),
    Failed(String),
}

fn documents_folder() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let documents = home.join("Documents");

    if documents.is_dir() { documents } else { home }
}

impl Shell {
    fn export(&mut self, format: Format, cx: &mut Context<Self>) {
        let StorageState::Ready(library) = self.storage.clone() else {
            return;
        };
        if matches!(self.transfer, Some(TransferStatus::Working(_))) {
            return;
        }
        self.transfer = Some(TransferStatus::Working(CHOOSING));
        cx.notify();

        let name = format.file_name(&dates::today());
        let chosen = cx.prompt_for_new_path(&documents_folder(), Some(&name));
        cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| match chosen {
                Ok(Ok(Some(path))) => this.save_export(library, format, path, cx),
                Ok(Ok(None)) => this.finish_transfer(None, cx),
                Ok(Err(_)) | Err(_) => {
                    let failed = "Could not open the save dialog. Try again.".to_owned();
                    this.finish_transfer(Some(TransferStatus::Failed(failed)), cx);
                }
            });
        })
        .detach();
    }

    fn save_export(
        &mut self,
        library: PathBuf,
        format: Format,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let target = path.clone();
        self.queued(
            cx,
            async move { export::save(&library, format, &target) },
            move |this, outcome, cx| {
                let status = match outcome {
                    Ok(saved) => TransferStatus::Done(format!(
                        "Saved {} to {}",
                        counted(saved.items, "item"),
                        saved.path.display()
                    )),
                    Err(error) => TransferStatus::Failed(export::failure_message(&error, &path)),
                };
                this.finish_transfer(Some(status), cx);
            },
        );
    }

    fn finish_transfer(&mut self, status: Option<TransferStatus>, cx: &mut Context<Self>) {
        if let Some(TransferStatus::Failed(message)) = &status {
            self.record(message, cx);
        }
        self.transfer = status;
        cx.notify();
    }

    pub(super) fn export_section(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let ready = matches!(&self.storage, StorageState::Ready(_));
        let working = matches!(self.transfer, Some(TransferStatus::Working(_)));

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Your library"),
            )
            .child(
                div()
                    .max_w(px(520.0))
                    .text_sm()
                    .text_color(rgb(palette.muted))
                    .child(EXPORT_NOTE),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .children(Format::ALL.map(|format| {
                        Button::new(format!("export-{}", format.key()))
                            .label(format.label())
                            .disabled(!ready || working)
                            .on_click(cx.listener(move |this, _, _, cx| this.export(format, cx)))
                    }))
                    .child(self.restore_button(cx)),
            )
            .children(self.transfer_message(palette))
            .into_any_element()
    }

    pub(super) fn transfer_message(&self, palette: &Palette) -> Option<AnyElement> {
        let message = match &self.transfer {
            None => None,
            Some(TransferStatus::Working(message)) => {
                Some(((*message).to_owned(), palette.muted, Role::Status))
            }
            Some(TransferStatus::Done(message)) => {
                Some((message.clone(), palette.status_done, Role::Status))
            }
            Some(TransferStatus::Failed(message)) => {
                Some((message.clone(), palette.danger, Role::Alert))
            }
        };

        message.map(|(message, color, role)| {
            div()
                .id("export-message")
                .role(role)
                .test_support()
                .aria_label(message.clone())
                .text_xs()
                .text_color(rgb(color))
                .child(message)
                .into_any_element()
        })
    }
}

pub(super) fn counted(count: usize, noun: &str) -> String {
    match count {
        1 => format!("1 {noun}"),
        count => format!("{count} {noun}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::counted;

    #[test]
    fn one_item_is_not_plural() {
        assert_eq!(counted(0, "item"), "0 items");
        assert_eq!(counted(1, "item"), "1 item");
        assert_eq!(counted(16, "item"), "16 items");
    }
}
