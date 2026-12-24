use std::future::Future;
use std::time::Duration;

use gpui_kit::{AnyWindowHandle, App, AppContext, Context, Window};
use loregalia_core::window::{self, Placement};
use loregalia_core::{Database, settings};

use super::Shell;
use crate::startup::StorageState;

const CLOSE_AFTER: Duration = Duration::from_secs(10);

impl Shell {
    pub(super) fn queued<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let previous = self.writes.take();
        self.writes = Some(cx.spawn(async move |this, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let outcome = cx.background_spawn(work).await;
            let _ = this.update(cx, |this, cx| done(this, outcome, cx));
        }));
    }

    pub fn close_when_saved(
        &mut self,
        placement: Placement,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let handle = window.window_handle();
        let StorageState::Ready(path) = self.storage.clone() else {
            cx.defer(move |cx| close(handle, cx));
            return;
        };

        self.queued(
            cx,
            async move { window::set_placement(&Database::open(path)?, placement) },
            move |this, outcome, cx| {
                if let Err(error) = outcome {
                    this.record_now(&format!("Could not save the window size: {error}"));
                }
                cx.defer(move |cx| close(handle, cx));
            },
        );
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(CLOSE_AFTER).await;
            cx.update(|cx| close(handle, cx));
        })
        .detach();
    }

    pub fn follow_system_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_appearance(window, |this, _, cx| {
            if this.theme == settings::Theme::System {
                crate::theme::apply_choice(this.theme, cx);
                cx.notify();
            }
        })
        .detach();
    }
}

fn close(window: AnyWindowHandle, cx: &mut App) {
    let _ = cx.update_window(window, |_, window, _| window.remove_window());
}
