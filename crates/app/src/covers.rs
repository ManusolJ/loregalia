use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{App, ImageCache, ImageCacheError, ImageCacheItem, RenderImage, Resource, Window};

pub const MOST_COVERS: usize = 256;
const TRY_AGAIN_AFTER: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct CoverImages {
    entries: HashMap<Resource, Entry>,
    clock: u64,
}

struct Entry {
    image: ImageCacheItem,
    used: u64,
    started: Instant,
}

impl Entry {
    fn new(resource: &Resource, used: u64, cx: &mut App) -> Self {
        Self {
            image: ImageCacheItem::new(resource, cx),
            used,
            started: Instant::now(),
        }
    }

    fn is_worth_another_try(&self) -> bool {
        self.started.elapsed() >= TRY_AGAIN_AFTER && matches!(self.image.get(), Some(Err(_)))
    }
}

impl CoverImages {
    fn evict_oldest(&mut self, window: &mut Window, cx: &mut App) {
        while self.entries.len() > MOST_COVERS {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(resource, _)| resource.clone());
            let Some(entry) = oldest.and_then(|resource| self.entries.remove(&resource)) else {
                return;
            };
            if let Some(Ok(image)) = entry.image.get() {
                cx.drop_image(image, Some(window));
            }
        }
    }
}

impl ImageCache for CoverImages {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        self.clock += 1;
        let used = self.clock;
        let entry = self
            .entries
            .entry(resource.clone())
            .or_insert_with(|| Entry::new(resource, used, cx));
        if entry.is_worth_another_try() {
            *entry = Entry::new(resource, used, cx);
        }
        entry.used = used;
        let image = entry.image.use_image(window);
        self.evict_oldest(window, cx);
        image
    }
}

#[cfg(test)]
mod tests {
    use super::{CoverImages, MOST_COVERS};
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        AppContext, Context, Entity, IntoElement, ParentElement, Render, Resource, TestAppContext,
        Window, WindowOptions, div, img,
    };

    struct Shelf {
        covers: Entity<CoverImages>,
        shown: Vec<usize>,
    }

    impl Render for Shelf {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .image_cache(self.covers.clone())
                .children(self.shown.iter().map(|number| img(address(*number))))
        }
    }

    fn address(number: usize) -> String {
        format!("https://example.test/{number}.png")
    }

    fn cover(number: usize) -> Resource {
        Resource::Uri(address(number).into())
    }

    #[gpui_kit::test]
    fn the_least_recently_shown_covers_are_dropped(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let window = cx
                .open_window(WindowOptions::default(), |_, cx| {
                    cx.new(|cx| Shelf {
                        covers: cx.new(|_| CoverImages::default()),
                        shown: (0..MOST_COVERS).collect(),
                    })
                })
                .unwrap();
            window
                .update(cx, |shelf, window, cx| {
                    shelf.shown = vec![0, MOST_COVERS];
                    cx.notify();
                    window.refresh();
                })
                .unwrap();
            cx.update_window(window.into(), |_, window, cx| window.render_frame(cx))
                .unwrap();

            let shelf = window.read(cx).unwrap();
            let covers = shelf.covers.read(cx);
            assert_eq!(covers.entries.len(), MOST_COVERS);
            assert!(covers.entries.contains_key(&cover(0)));
            assert!(covers.entries.contains_key(&cover(MOST_COVERS)));
            assert!(!covers.entries.contains_key(&cover(1)));
        });
    }
}
