# Design

Dark first, with a light theme one setting away. A new view should be buildable from this page
without opening another view to copy values.

The direction: covers carry the colour, and the chrome stays quiet. Neutrals lean toward ink blue,
and one warm amber accent marks what is selected or primary. A row shows one thing; everything you
can do with an item lives in its detail panel.

## Color tokens

Values live in `crates/app/src/theme.rs` and nowhere else. Its tests enforce the contrast
requirements below. Tokens are named by role, never by color.

| Token                       | Role                                                    | Contrast needed |
| --------------------------- | ------------------------------------------------------- | --------------- |
| `bg`                        | Window background                                       | -               |
| `surface`                   | Sidebar, cards, panels, inputs                          | -               |
| `raised`                    | Menus, popovers, dialogs, drawers                       | -               |
| `sunken`                    | Segmented controls, cover placeholders                  | -               |
| `content`                   | Body text, titles                                       | 7:1             |
| `muted`                     | Secondary text: year, runtime, counts, placeholders     | 4.5:1           |
| `line`                      | Dividers, card edges; decorative only                   | -               |
| `line_strong`               | Outlines of controls: inputs, checkboxes                | 3:1             |
| `accent`                    | Links, primary buttons, focused rows, selection         | 4.5:1           |
| `on_accent`                 | Text and icons on an `accent` fill                      | 4.5:1           |
| `focus`                     | Focus ring of controls, drawn at 50%                    | 3:1 at 50%      |
| `danger`                    | Destructive actions, error text                         | 4.5:1           |
| `on_danger`                 | Text on a `danger` fill                                 | 4.5:1           |
| `status_*`                  | Status category colors                                  | 3:1             |

Elevation is a lighter surface: `bg`, then `surface`, then `raised`. `sunken` sits below `bg`.
The light theme has white `surface` and `raised`, so a drawer there also gets a shadow.

`content`, `muted` and `accent` also keep 4.5:1 on a selected row. `gpui-kit` derives some colors of
its own, such as the danger button, the switch and the title bar, so `theme::apply` sets those from
the palette too. A new component needs the same check.

## Type

The system font (D-13). Titles use its Display cut, Segoe UI Variable Display, which Windows 11
ships, so there is still nothing to bundle. Nothing goes below 12 px. Use three weights only: 400,
500, 600.

| Role                                 | Size / line height | Weight             |
| ------------------------------------ | ------------------ | ------------------ |
| Metadata: year, runtime, chip label  | 12 / 16            | 500                |
| UI default: rows, buttons, inputs    | 14 / 20            | 400; 500 on buttons |
| Reading: synopsis, descriptions      | 16 / 24            | 400                |
| Section headings                     | 16 / 24            | 600                |
| Detail title (Display)               | 24 / 28            | 600                |
| Page title (Display)                 | 28 / 34            | 600                |

Reading text is capped at about 65 characters wide. In code, use the names in
`crates/app/src/metrics.rs` (`meta`, `body`, `reading`, `section_title`, `detail_title`,
`page_title`) instead of sizes. The same file holds the radii and the chip and icon sizes.

## Spacing and density

Compact, because a planner is long lists. Use only these steps: 4, 8, 12, 16, 24, 32 px. Tightly
packed rows, such as the sidebar and segmented controls, may use 2 px.

| Element                 | Spacing                         |
| ----------------------- | ------------------------------- |
| Control (button, input) | 32 px tall, 12 px side padding  |
| Icon-only button        | 32 x 32 px                      |
| List row                | 8 px padding, 12 px gap, 10 px radius |
| Card or panel           | 16 px padding                   |
| Detail panel            | 24 px padding                   |
| Between sections        | 24 px                           |
| Page gutter             | 32 px                           |

Nothing clickable is smaller than 24 x 24 px.

## Radius and borders

- 6 px: buttons, inputs, chips, covers.
- 8 px: cards, panels, menus, dialogs.
- 10 px: list rows and tiles.
- Borders are 1 px: `line` on cards and dividers, `line_strong` on controls. Rows, tiles and pick
  cards reserve 2 px for their focus border, so nothing moves when it shows.

## Window and layout

The window first opens at 1280 x 800 and then reopens where it was closed, on the same monitor
(D-47). Its minimum is 960 x 600, or the usable screen if that is smaller. The app draws its own
title bar (D-50): 34 px of `surface` with the icon, the name and the window buttons. Below it are
three regions: sidebar, main and detail.

| Window width | Sidebar             | Detail                    |
| ------------ | ------------------- | ------------------------- |
| 1280 and up  | 240 px, with labels | Docked on the right, 360 px |
| 1024-1279    | 240 px, with labels | Drawer over the main area |
| 960-1023     | 64 px icon rail     | Drawer over the main area |

- **Sidebar:** Library (All items, Up next, Coming soon, Finished, Pick for me) and Lists, each row
  with its count, and Settings and About at the bottom. When a newer version exists, a row above
  Settings says so and opens the download page (D-43). It is a plain row, never a dialog.
- **Main:** a page header with the title in the Display face, its count, a search box (Ctrl+F), list
  actions as icon buttons and one primary Add item button, then a toolbar (kind filter on library
  views, sort and Add existing item on lists, and Filter and the List or Grid switch on both).
  Header and content share one column, at most 1280 px wide and centered beyond that.
- **Pages:** Pick for me, forms, Settings and About start at the same place as the library's title.
  Pick for me is at most 760 px wide and the others 640 px. Settings and About are cards with a
  section heading. Every page opens at its top.
- **List:** rows split by a `line` divider, with statuses in their own 104 px column so they align.
  All items opens with an Up next shelf of 112 px covers for items in progress or on hold. The shelf
  is always one row, so opening the details never moves the list. "All 9" opens the rest when they
  do not fit.
- **Grid:** 144 px covers with title, kind, year and status, 12 px apart. The arrows that reorder a
  list are in the list layout only. The choice is remembered in the `settings` table, and new
  libraries start as a list.
- **Large libraries:** a list row is 85 px and a grid tile 312 px tall, whatever is in them, because
  only those near the window are drawn. Text that does not fit is cut, never wrapped. Changing an item,
  opening a form or opening the details keeps your place; a new shelf, search, sort or layout starts
  at the top.
- **Manual order:** arrows move an item one step, and clicking twice in the same place moves the
  same item twice. The details of an item opened from a list offer Move to top and Move to bottom.
- **Coming soon:** a library shelf. Rows add the date in `accent` after the year, and tiles show it in
  place of kind and year: "Out tomorrow", "Out in 3 days" up to 14 days ahead, "Out 15 Dec 2026",
  "Season 4: out 9 Jul 2027", "Expected in 2027" or "Out since 20 Nov 2026".
- **Pick for me:** three questions (what, how long, genre), then Show others with how many fit, then
  three cards with an 80 x 120 px cover, up to three reasons and one Start or Resume button. All three
  fit the default window. A started card stays, so the page never moves under the pointer.
- **Finding:** the search box matches every word of a title, ignoring accents and case. Sort and
  filter opens a panel under the toolbar with the sort order and the tags; an item needs every chosen
  tag. Leaving the page clears the search and the tags, not the sort. While a list is filtered, its
  move buttons are hidden, because the neighbours you would move past are too.
- **Forms** replace the page and its header. Add an item starts with the search box focused, and
  results show their cover; typing the title by hand is always offered below. A form comes back with
  what was typed when saving fails. An item from a source keeps that source's kind (D-48).
- **Destructive actions** are quiet until confirmed: no fill on Delete, and the filled danger button
  appears only in the confirmation, next to what will be lost. The question starts on Cancel, and
  cancelling a delete returns to the same details. Seasons and tags ask in their own row.
- **Tags:** one field finds a tag as you type and adds it when it is new. The list below it is at
  most 240 px tall, with a check on the tags in use.
- **Detail:** clicking a row or a shelf tile opens it. It holds the cover, status picker, synopsis
  (280 characters, cut on a word, with Show more), facts as label and value rows, seasons, tags,
  lists, Edit and Delete, and a link to the source. TVmaze's also links its license. A fact the
  source does not have has no row. Another item opens from the top. The drawer slides in over 180 ms
  and takes every click on it; rows beside it can still be clicked.

## Keyboard

- **Tab** reaches a list or grid once, not every item. Arrow keys, Page Up, Page Down, Home and End
  move inside it.
- **Enter or Space** on an item opens its details and moves there. On a button inside a row, it
  presses the button.
- **Esc** closes the innermost thing: a small panel, then a form or question, then the search, then
  the details, which returns to the item they came from, then Sort and filter.
- **Ctrl+F** goes to the search box.
- A focused control is scrolled into view. When a focused control disappears, focus goes somewhere
  that is still drawn, or the shortcuts would stop working.
- Everything that can be clicked can be reached, links included. Choices tell a screen reader which
  one is chosen (`.toggled(..)`), not only by color.

## Covers

- One ratio: 2:3, cropped and centered (`ObjectFit::Cover`).
- No image: a `sunken` tile with the media-kind icon in `muted`. Never show a broken image.
- Row covers are 40 x 60 px; shelf tiles and the detail cover are 112 x 168 px; grid covers
  are 144 x 216 px.
- 6 px radius with a `line` edge, so a dark poster does not dissolve into the background.
- Off-screen covers do not load, and at most 256 stay decoded in memory (`covers.rs`). A cover that
  failed is tried again after two minutes.

## States

| State    | Looks like                                                          |
| -------- | ------------------------------------------------------------------- |
| Hover    | Rows and ghost buttons: `content` at 5%. Filled buttons: `accent` at 90% |
| Selected | `accent` at 15%; text stays `content`. In a segmented control, also a 2 px `accent` bar under it |
| Focus    | Rows and tiles: a 2 px `accent` border. Controls: a 3 px ring in `focus` at 50%. Never removed without a replacement |
| Disabled | 50% opacity, no hover change                                        |
| Invalid  | `danger` border, plus a 12 px `danger` message; never color alone   |
| Loading  | Blocks of `content` at 5%                                           |
| Failed save | A banner above the page with a `danger` border and Dismiss. The page stays |
| Failed load | Its own screen with the reason and Try again, never the empty library's |
| No match | Its own empty state, never the empty library's, with Clear search and filters |
| Empty    | An icon in a `surface` circle, what is empty, one hint, and an action when there is one |

The detail drawer slides in over 180 ms. Nothing else moves on its own, apart from small transitions
inside `gpui-kit`'s components. All motion is off when Windows' animation effects were off as the
app started.

## Statuses

The set of statuses can grow, so color comes from a status's category, not the status itself. A new
status picks a category and inherits its color and icon (D-04).

| Category  | Examples                   | Token            | Lucide icon     |
| --------- | -------------------------- | ---------------- | --------------- |
| `planned` | To watch, To read, To play | `status_planned` | `circle-dashed` |
| `active`  | In progress                | `status_active`  | `circle-play`   |
| `paused`  | On hold                    | `status_paused`  | `circle-pause`  |
| `done`    | Watched, Read, Played      | `status_done`    | `circle-check`  |
| `dropped` | Dropped                    | `status_dropped` | `circle-x`      |

A status chip is the icon plus the label, never a colored dot alone: 24 px tall, the category color
at 15% behind it, the icon in the category color, and the label in `content`. In rows it only
shows the status; the detail panel changes it, with one button per status.

Media kinds (movie, show, book, game) get the icons `film`, `tv`, `book-open` and `gamepad-2` in
`muted`, with no color of their own.

## Icons

Lucide, through `gpui-kit`'s bundled assets, so they work offline. 16 px next to body text, 20 px in
the sidebar and wherever an icon stands alone.

## Theme

The setting offers Dark (the default), Light and System. Apply a choice with `theme::apply`, which
also updates `gpui-kit`'s component colors. System follows Windows while the app is open. The choice
is stored in the `settings` table (D-14).
