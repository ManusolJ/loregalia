pub mod covers;
pub mod http;
pub mod metrics;
pub mod shell;
pub mod single_instance;
pub mod startup;
pub mod theme;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::{
    AnyWindowHandle, App, AppContext, Bounds, Entity, Pixels, PlatformDisplay, Size,
    TitlebarOptions, Window, WindowBounds, WindowOptions, point, px, size,
};
use interprocess::local_socket::Listener;
use loregalia_core::images::CoverCache;
use loregalia_core::settings::Theme;
use loregalia_core::window::{Area, Display, Placement};
use loregalia_core::{Database, items};

use crate::shell::Shell;
use crate::startup::StorageState;
pub const APP_ID: &str = "com.manu.loregalia";

const APP_TITLE: &str = "Loregalia";

pub fn init(cx: &mut App, theme: Theme) {
    gpui_kit::init(cx);
    shell::bind_keys(cx);
    theme::apply_choice(theme, cx);
    cx.set_http_client(Arc::new(http::ImageHttpClient::new(
        cx.background_executor().clone(),
    )));
}

pub fn use_cover_cache(storage: &StorageState, cx: &mut App) {
    let StorageState::Ready(database_path) = storage else {
        return;
    };
    let Some(data_directory) = database_path.parent() else {
        return;
    };
    let covers = CoverCache::in_data_folder(data_directory);
    cx.set_http_client(Arc::new(http::ImageHttpClient::with_cover_cache(
        cx.background_executor().clone(),
        covers.clone(),
    )));

    let database_path = database_path.clone();
    cx.background_spawn(async move {
        if let Ok(database) = Database::open(&database_path)
            && let Ok(library) = items::all(&database)
        {
            let urls = library.iter().filter_map(|item| item.cover_url.as_deref());
            let _ = covers.keep_only(urls, SystemTime::now());
        }
    })
    .detach();
}

pub fn focus_on_request(window: AnyWindowHandle, listener: Listener, cx: &mut App) {
    let executor = cx.background_executor().clone();

    cx.spawn(async move |cx| {
        let mut listener = listener;
        loop {
            let (returned, request) = executor
                .spawn(async move {
                    let request = single_instance::wait_for_focus_request(&listener);
                    (listener, request)
                })
                .await;
            listener = returned;

            match request {
                Ok(true) => {
                    let _ = cx.update_window(window, |_, window, _| window.activate_window());
                }
                Ok(false) => {}
                Err(_) => executor.timer(LISTEN_AGAIN_AFTER).await,
            }
        }
    })
    .detach();
}

const LISTEN_AGAIN_AFTER: Duration = Duration::from_secs(1);
const MIN_WIDTH: f32 = 960.0;
const MIN_HEIGHT: f32 = 600.0;

pub fn window_options(saved: Option<Placement>, cx: &App) -> WindowOptions {
    let displays = cx.displays();
    let known: Vec<Display> = displays
        .iter()
        .map(|display| Display {
            area: area_of(display.bounds()),
            id: identity(display.as_ref()),
        })
        .collect();
    let restored = saved.and_then(|placement| {
        let display = displays.get(placement.display_among(&known)?)?;
        Some((placement, display.id()))
    });
    let screen = restored
        .and_then(|(_, id)| displays.iter().find(|display| display.id() == id).cloned())
        .or_else(|| cx.primary_display())
        .map(|display| display.visible_bounds().size);
    let minimum = minimum_size(screen);
    let (window_bounds, display_id) = match restored {
        Some((placement, display)) => (bounds_of(placement, minimum), Some(display)),
        None => (
            WindowBounds::Windowed(Bounds::centered(None, size(px(1280.0), px(800.0)), cx)),
            None,
        ),
    };

    WindowOptions {
        window_bounds: Some(window_bounds),
        display_id,
        window_min_size: Some(minimum),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_TITLE.into()),
            appears_transparent: true,
            ..Default::default()
        }),
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    }
}

fn identity(display: &dyn PlatformDisplay) -> Option<u128> {
    display.uuid().ok().map(|id| id.as_u128())
}

fn minimum_size(screen: Option<Size<Pixels>>) -> Size<Pixels> {
    let wanted = size(px(MIN_WIDTH), px(MIN_HEIGHT));

    screen.map_or(wanted, |screen| {
        size(
            wanted.width.min(screen.width),
            wanted.height.min(screen.height),
        )
    })
}

fn area_of(bounds: Bounds<Pixels>) -> Area {
    Area {
        x: bounds.origin.x.as_f32(),
        y: bounds.origin.y.as_f32(),
        width: bounds.size.width.as_f32(),
        height: bounds.size.height.as_f32(),
    }
}

fn bounds_of(placement: Placement, minimum: Size<Pixels>) -> WindowBounds {
    let Area {
        x,
        y,
        width,
        height,
    } = placement.area;
    let bounds = Bounds {
        origin: point(px(x), px(y)),
        size: size(px(width).max(minimum.width), px(height).max(minimum.height)),
    };
    if placement.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    }
}

pub fn placement_of(bounds: WindowBounds, display: Option<u128>) -> Placement {
    let (area, maximized) = match bounds {
        WindowBounds::Windowed(bounds) => (bounds, false),
        WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, true),
    };
    Placement {
        area: area_of(area),
        maximized,
        display,
    }
}

pub fn finish_before_closing(shell: &Entity<Shell>, window: &mut Window, cx: &App) {
    let shell = shell.downgrade();
    let closing = Rc::new(Cell::new(false));
    window.on_window_should_close(cx, move |window, cx| {
        if closing.replace(true) {
            return false;
        }
        let display = window
            .display(cx)
            .and_then(|display| identity(display.as_ref()));
        let placement = placement_of(window.window_bounds(), display);

        shell
            .update(cx, |shell, cx| {
                shell.close_when_saved(placement, window, cx)
            })
            .is_err()
    });
}

#[cfg(test)]
mod tests {
    use super::{bounds_of, minimum_size, placement_of};
    use gpui_kit::{Bounds, WindowBounds, point, px, size};
    use loregalia_core::window::{Area, Placement};

    fn bounds(x: f32, y: f32, width: f32, height: f32) -> Bounds<gpui_kit::Pixels> {
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(width), px(height)),
        }
    }

    #[test]
    fn a_closed_window_is_saved_with_its_restore_size() {
        let maximized = WindowBounds::Maximized(bounds(-1600.0, 20.0, 1400.0, 900.0));
        let saved = placement_of(maximized, Some(7));

        assert_eq!(
            saved,
            Placement {
                area: Area {
                    x: -1600.0,
                    y: 20.0,
                    width: 1400.0,
                    height: 900.0
                },
                maximized: true,
                display: Some(7),
            }
        );
        assert!(
            placement_of(
                WindowBounds::Fullscreen(bounds(0.0, 0.0, 1280.0, 800.0)),
                None
            )
            .maximized
        );
        assert!(
            !placement_of(
                WindowBounds::Windowed(bounds(0.0, 0.0, 1280.0, 800.0)),
                None
            )
            .maximized
        );
    }

    #[test]
    fn a_saved_window_reopens_the_same_way() {
        for closed in [
            WindowBounds::Maximized(bounds(10.0, 20.0, 1300.0, 820.0)),
            WindowBounds::Windowed(bounds(2000.0, 40.0, 1024.0, 700.0)),
        ] {
            assert_eq!(
                bounds_of(placement_of(closed, None), minimum_size(None)),
                closed
            );
        }
    }

    #[test]
    fn a_saved_window_never_opens_below_the_minimum_size() {
        let tiny = Placement {
            area: Area {
                x: 0.0,
                y: 0.0,
                width: 300.0,
                height: 200.0,
            },
            maximized: false,
            display: None,
        };

        assert_eq!(
            bounds_of(tiny, minimum_size(None)),
            WindowBounds::Windowed(bounds(0.0, 0.0, 960.0, 600.0))
        );
    }

    #[test]
    fn the_smallest_window_always_fits_the_screen() {
        assert_eq!(
            minimum_size(Some(size(px(960.0), px(492.0)))),
            size(px(960.0), px(492.0))
        );
        assert_eq!(
            minimum_size(Some(size(px(1920.0), px(1032.0)))),
            size(px(960.0), px(600.0))
        );
    }
}
