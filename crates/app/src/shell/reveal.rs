use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Div, FocusHandle, Pixels, ScrollHandle, WeakFocusHandle, Window, div,
    point, px,
};

pub(super) struct Reveal {
    pub(super) scroll: ScrollHandle,
    handles: RefCell<Vec<FocusHandle>>,
    seen: Rc<RefCell<Option<WeakFocusHandle>>>,
}

impl Reveal {
    pub(super) fn new() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            handles: RefCell::default(),
            seen: Rc::default(),
        }
    }

    pub(super) fn nested(&self) -> Self {
        Self {
            scroll: self.scroll.clone(),
            handles: RefCell::default(),
            seen: self.seen.clone(),
        }
    }

    pub(super) fn to_top(&self) {
        self.scroll.set_offset(point(px(0.0), px(0.0)));
    }

    pub(super) fn is_focused(&self, window: &Window) -> bool {
        self.handles
            .borrow()
            .iter()
            .any(|handle| handle.is_focused(window))
    }

    fn handles_for(&self, sections: usize, cx: &App) -> Vec<FocusHandle> {
        let mut handles = self.handles.borrow_mut();
        while handles.len() < sections {
            handles.push(cx.focus_handle());
        }

        handles.iter().take(sections).cloned().collect()
    }

    pub(super) fn column(&self, sections: Vec<AnyElement>, cx: &App) -> Div {
        let (scroll, seen) = (self.scroll.clone(), self.seen.clone());
        let handles = self.handles_for(sections.len(), cx);
        let tracked = handles.clone();

        div()
            .on_children_prepainted(move |bounds, window, cx| {
                let focused = window.focused(cx).map(|handle| handle.downgrade());
                if *seen.borrow() == focused {
                    return;
                }
                let section = handles
                    .iter()
                    .zip(&bounds)
                    .find(|(handle, _)| handle.contains_focused(window, cx));
                let Some((_, section)) = section else {
                    return;
                };
                *seen.borrow_mut() = focused;
                if window.last_input_was_keyboard()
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
                    .zip(tracked)
                    .map(|(section, handle)| div().track_focus(&handle).child(section)),
            )
    }
}

fn shift(section: Bounds<Pixels>, view: Bounds<Pixels>) -> Option<Pixels> {
    let covers = section.top() <= view.top() && section.bottom() >= view.bottom();
    if view.size.height <= px(0.0) || covers {
        None
    } else if section.top() < view.top() {
        let all = view.top() - section.top();
        Some(all.min(view.bottom() - section.bottom()).max(px(0.0)))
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
        assert_eq!(shift(rows(0.0, 900.0), view), None);
        assert_eq!(shift(rows(600.0, 50.0), rows(0.0, 0.0)), None);
    }
}
