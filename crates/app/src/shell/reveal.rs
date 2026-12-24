use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Div, FocusHandle, Pixels, ScrollHandle, Window, div, point, px,
};

const MOST_SECTIONS: usize = 16;

pub(super) struct Reveal {
    pub(super) scroll: ScrollHandle,
    handles: Vec<FocusHandle>,
    seen: Rc<RefCell<Option<FocusHandle>>>,
}

impl Reveal {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            scroll: ScrollHandle::new(),
            handles: (0..MOST_SECTIONS).map(|_| cx.focus_handle()).collect(),
            seen: Rc::default(),
        }
    }

    pub(super) fn to_top(&self) {
        self.scroll.set_offset(point(px(0.0), px(0.0)));
    }

    pub(super) fn is_focused(&self, window: &Window) -> bool {
        self.handles.iter().any(|handle| handle.is_focused(window))
    }

    pub(super) fn column(&self, sections: Vec<AnyElement>) -> Div {
        let (scroll, seen) = (self.scroll.clone(), self.seen.clone());
        let handles = self.handles.clone();

        div()
            .on_children_prepainted(move |bounds, window, cx| {
                let focused = window.focused(cx);
                if *seen.borrow() == focused {
                    return;
                }
                seen.borrow_mut().clone_from(&focused);
                if !window.last_input_was_keyboard() {
                    return;
                }
                let section = handles
                    .iter()
                    .zip(&bounds)
                    .find(|(handle, _)| handle.contains_focused(window, cx));
                if let Some((_, section)) = section
                    && let Some(shift) = shift(*section, scroll.bounds())
                {
                    let offset = scroll.offset();
                    scroll.set_offset(point(offset.x, offset.y + shift));
                    window.on_next_frame(|window, _| window.refresh());
                }
            })
            .flex()
            .flex_col()
            .children(
                sections
                    .into_iter()
                    .zip(&self.handles)
                    .map(|(section, handle)| div().track_focus(handle).child(section)),
            )
    }
}

fn shift(section: Bounds<Pixels>, view: Bounds<Pixels>) -> Option<Pixels> {
    if view.size.height <= px(0.0) {
        None
    } else if section.top() < view.top() {
        Some(view.top() - section.top())
    } else if section.bottom() > view.bottom() {
        let all = view.bottom() - section.bottom();
        Some(all.max(view.top() - section.top()))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::shift;
    use gpui_kit::{Bounds, Pixels, point, px, size};

    fn rows(top: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(0.0), px(top)), size(px(100.0), px(height)))
    }

    #[test]
    fn a_section_is_moved_only_as_far_as_needed() {
        let view = rows(100.0, 400.0);

        assert_eq!(shift(rows(150.0, 100.0), view), None);
        assert_eq!(shift(rows(40.0, 100.0), view), Some(px(60.0)));
        assert_eq!(shift(rows(450.0, 100.0), view), Some(px(-50.0)));
        assert_eq!(shift(rows(300.0, 900.0), view), Some(px(-200.0)));
        assert_eq!(shift(rows(600.0, 50.0), rows(0.0, 0.0)), None);
    }
}
