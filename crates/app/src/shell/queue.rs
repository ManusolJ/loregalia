use std::future::Future;
use std::time::Duration;

use gpui_kit::{AnyWindowHandle, App, AppContext, Context, Window};
use loregalia_core::window::{self, Placement};
use loregalia_core::{Database, settings};

use super::Shell;
use crate::startup::StorageState;

const LOOK_AGAIN_AFTER: Duration = Duration::from_millis(20);
const CLOSE_AFTER: Duration = Duration::from_secs(10);

impl Shell {
    pub(super) fn queued<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        self.waiting += 1;
        let previous = self.writes.take();
        self.writes = Some(cx.spawn(async move |this, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let outcome = cx.background_spawn(work).await;
            let _ = this.update(cx, |this, cx| {
                this.waiting = this.waiting.saturating_sub(1);
                done(this, outcome, cx);
            });
        }));
    }

    pub(super) fn after_writes<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        self.queued(cx, async {}, move |this, (), cx| {
            this.waiting += 1;
            let task = cx.background_spawn(work);
            cx.spawn(async move |this, cx| {
                let outcome = task.await;
                let _ = this.update(cx, |this, cx| {
                    this.waiting = this.waiting.saturating_sub(1);
                    done(this, outcome, cx);
                });
            })
            .detach();
        });
    }

    pub fn close_when_saved(
        &mut self,
        placement: Placement,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let handle = window.window_handle();
        if let StorageState::Ready(path) = self.storage.clone() {
            self.queued(
                cx,
                async move { window::set_placement(&Database::open(path)?, placement) },
                |this, outcome, _| {
                    if let Err(error) = outcome {
                        this.record_now(&format!("Could not save the window size: {error}"));
                    }
                },
            );
        }
        self.close_when_idle(handle, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CLOSE_AFTER).await;
            let _ = this.update(cx, |this, cx| {
                this.record_now(&format!(
                    "Closed with {} changes still waiting to be saved",
                    this.waiting
                ));
                cx.defer(move |cx| close(handle, cx));
            });
        })
        .detach();
    }

    fn close_when_idle(&mut self, handle: AnyWindowHandle, cx: &mut Context<Self>) {
        let pause = cx.background_executor().timer(LOOK_AGAIN_AFTER);
        self.queued(cx, pause, move |this, (), cx| {
            if this.waiting == 0 {
                cx.defer(move |cx| close(handle, cx));
            } else {
                this.close_when_idle(handle, cx);
            }
        });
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
