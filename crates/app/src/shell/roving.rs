use gpui_kit::{Context, Window};
use loregalia_core::items;

use super::{Screen, Shell};

#[derive(Clone, Copy)]
pub(super) enum Step {
    Row(isize),
    Tile(isize),
    Page(isize),
    First,
    Last,
}

pub(super) fn stepped(at: usize, step: Step, columns: usize, page: usize, last: usize) -> usize {
    let by_rows = |rows: isize| {
        let wanted = at as isize + rows * columns as isize;
        let same_row = at / columns == last / columns;
        match usize::try_from(wanted) {
            Ok(wanted) if wanted <= last => wanted,
            Ok(_) if same_row => at,
            Ok(_) => last,
            Err(_) => at % columns,
        }
    };

    match step {
        Step::Row(rows) => by_rows(rows),
        Step::Page(pages) => by_rows(pages * page as isize),
        Step::Tile(tiles) => at.saturating_add_signed(tiles).min(last),
        Step::First => 0,
        Step::Last => last,
    }
}

impl Shell {
    pub(super) fn step_row(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let (columns, pitch) = self.list_shape();
        if matches!(step, Step::Tile(_)) && columns == 1 {
            cx.propagate();
            return;
        }
        let next = {
            let shown = self.shown_items();
            let Some(last) = shown.len().checked_sub(1) else {
                return;
            };
            let at = self.cursor_index(&shown).unwrap_or(0);
            let next = stepped(at, step, columns, self.viewport.rows_in_page(pitch), last);
            shown.get(next).map(|item| item.id.clone())
        };

        if let Some(id) = next {
            if let Some(handle) = self.row_focus.get(&id) {
                handle.focus(window, cx);
            }
            self.cursor = Some(id);
            cx.notify();
        }
    }

    pub(super) fn cursor_index(&self, items: &[&items::Item]) -> Option<usize> {
        let cursor = self.cursor.as_deref()?;
        items.iter().position(|item| item.id == cursor)
    }

    pub(super) fn activate_item(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let on_row = self
            .row_focus
            .get(id)
            .is_some_and(|handle| handle.is_focused(window));
        if on_row {
            self.open_from_keyboard(id.to_owned(), window, cx);
        } else {
            cx.propagate();
        }
    }

    pub(super) fn open_from_keyboard(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_detail(id, cx);
        self.detail_focus.focus(window, cx);
    }

    fn draws_item(&self, id: &str) -> bool {
        !self.has_editor()
            && match self.screen {
                Screen::Library => self.shown_items().iter().any(|item| item.id == id),
                Screen::Pick => self.pick.shows(id),
                Screen::About | Screen::Settings => false,
            }
    }

    pub(super) fn rescue_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let draws_detail =
            matches!(self.screen, Screen::Library | Screen::Pick) && self.detail_item().is_some();
        let asks = self.confirm_remove_keys
            || self.confirm_delete_season.is_some()
            || self.confirm_delete.is_some()
            || self.confirm_delete_item.is_some()
            || self.pending_restore.is_some();
        if self.panel.is_focused(window) && draws_detail {
            self.detail_focus.focus(window, cx);
        }
        let stranded = (self.detail_focus.is_focused(window) && !draws_detail)
            || (self.confirm_focus.is_focused(window) && !asks)
            || self.panel.is_focused(window)
            || self.page.is_focused(window)
            || self
                .followed
                .as_deref()
                .is_some_and(|id| !self.draws_item(id));

        if stranded || window.focused(cx).is_none() {
            self.focus_handle.focus(window, cx);
        }
    }

    pub(super) fn focus_item(&self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_editor() {
            return;
        }
        let handle = self.row_focus.get(id).filter(|_| self.draws_item(id));

        handle.unwrap_or(&self.focus_handle).focus(window, cx);
    }

    pub(super) fn focus_after_panel(&self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = if self.detail.is_some() {
            &self.detail_focus
        } else {
            &self.focus_handle
        };
        handle.focus(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{Step, stepped};

    #[test]
    fn rows_step_one_at_a_time_and_stop_at_the_ends() {
        assert_eq!(stepped(3, Step::Row(1), 1, 8, 9), 4);
        assert_eq!(stepped(9, Step::Row(1), 1, 8, 9), 9);
        assert_eq!(stepped(0, Step::Row(-1), 1, 8, 9), 0);
        assert_eq!(stepped(2, Step::Page(1), 1, 8, 9), 9);
        assert_eq!(stepped(5, Step::First, 1, 8, 9), 0);
        assert_eq!(stepped(5, Step::Last, 1, 8, 9), 9);
    }

    #[test]
    fn a_grid_keeps_the_column_and_reaches_a_short_last_row() {
        assert_eq!(stepped(1, Step::Row(1), 4, 2, 9), 5);
        assert_eq!(stepped(7, Step::Row(1), 4, 2, 9), 9);
        assert_eq!(stepped(8, Step::Row(1), 4, 2, 9), 8);
        assert_eq!(stepped(2, Step::Row(-1), 4, 2, 9), 2);
        assert_eq!(stepped(3, Step::Tile(1), 4, 2, 9), 4);
        assert_eq!(stepped(0, Step::Tile(-1), 4, 2, 9), 0);
    }
}
