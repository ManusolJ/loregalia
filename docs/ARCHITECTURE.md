# Architecture

One Rust workspace builds one desktop binary and a small metadata relay (D-24). All logic, storage
and network code lives in a crate that knows nothing about the UI, so most work can be tested in
milliseconds without a window.

```text
crates/app    GPUI views, theme, window. Depends on core and gpui-kit.
crates/core   Domain types, storage, metadata providers. No GPUI.
crates/relay  The metadata relay server (D-27). Depends on core, never on GPUI or app.
xtask         The gate and project rules. Standard library only.
```

Add modules to `core` as features need them, such as `items`, `lists`, `tags`, `statuses`, `storage`
and `providers`. Do not create empty ones ahead of time.

## How a feature is built

Work inward from the screen, in this order:

1. **The shape:** what the screen needs to show, as a Rust type in `core`.
2. **Storage:** a migration first, so the schema is versioned from the first row.
3. **Pure logic:** normalizing titles and years, status rules, mapping provider JSON. These are
   functions over values, holding no connection and no client.
4. **The I/O edge:** queries for one feature, or one client per metadata source. Keep it thin.
5. **The view:** in `crates/app`, with a UI test that clicks through it.

If a test needs more infrastructure than it did yesterday, the code moved in the wrong direction.

## Threads

GPUI renders on the main thread, so a slow call in `render` or an event handler freezes the window.
Disk and network work runs in `cx.background_spawn`, and results come back through an entity update
followed by `cx.notify()`.

**Changes are saved one at a time, in the order they were made (D-49).** Whatever the user changes,
in the library, the settings or the keys, goes through `Shell::queued` in `shell/queue.rs`, never
straight to `cx.background_spawn`, or a slow save could overwrite a newer one. An export waits for
earlier changes but does not hold back later ones (`after_writes`). Closing waits until the queue is
empty, for at most 10 seconds, and logs how many changes it had to leave.

What is fetched from the network (details, new seasons, the update check) skips the queue, because a
slow source would hold back the user's changes. Closing does not wait for it.

## The window's state

`Shell` is the one entity that draws the window. Its state is split by purpose:

| Where               | What it holds                                                                    |
| ------------------- | -------------------------------------------------------------------------------- |
| `shell/model.rs`    | `Library`: everything loaded from the database, and the questions asked of it    |
| `shell/open.rs`     | `Form`, the one form or question that replaces the page, and `Panels`, the small panels inside it |
| `shell/drafts.rs`   | Gives a form back when its save fails                                            |
| `shell/roving.rs`   | Moving through items with the keyboard, and where focus goes when something closes |
| `shell/reveal.rs`   | Scrolling a focused control into view                                            |
| `shell/viewport.rs` | Which rows are near the window (D-39)                                            |

A long-lived `FocusHandle` stays focused after its element is gone, and then no shortcut works. Add
a new one to `rescue_focus` in `roving.rs`.

## Data

- One SQLite file in `%APPDATA%\loregalia\`, never beside an installed executable (D-29).
- **Portable mode (D-30):** a file named `portable` next to the `.exe` keeps the data in a `data`
  folder beside it instead. `scripts/package-portable.ps1` builds that zip.
- Access through `rusqlite` with the `bundled` feature (D-01). Add it with the first storage task.
- `PRAGMA foreign_keys = ON` on every connection, because SQLite ships with it off and
  `ON DELETE CASCADE` silently does nothing without it.
- Tables are `STRICT`, or an `INTEGER` column will happily store text.
- Migrations are append-only and run at startup, before the first window opens. A wrong migration
  gets a new one that fixes it. Test on a database the previous version wrote, not only a fresh one.
- The data folder was `com.manu.loregalia` before D-29. At startup an old folder is renamed to
  `loregalia` when the new one does not exist yet; if the rename fails, the app keeps using the old
  folder and logs why. Renaming the folder again needs the same care, or the app starts empty.
- `com.manu.loregalia` stays the app's identity: the window's app ID and the installer's
  identifier.

## Data model

These rules follow from D-02 to D-08. They are not a schema: add tables only when a feature needs
them.

- **IDs:** a UUID v7, stored as `TEXT`. Approved dependency: `uuid`, added with the first table that
  needs it.
- **Items:** unique by `(source, external_id)` when they come from a lookup. Hand-typed items have no
  source, and `source` being null means "typed by hand", not "the lookup failed".
- **Duplicates:** when a hand-typed item matches an existing title and media kind, ignoring case,
  warn and let the user continue.
- **Kind (D-48):** an item from a source keeps its kind. A hand-typed one can change: it keeps the
  status of the same category and its finish date, and a show that becomes something else loses its
  seasons.
- **What the user corrected:** a lookup carries the source's own title and year beside the ones
  being saved, so a refresh can tell which fields the user changed.
- **Seasons:** a child table of shows, with `season_number` and its own status. They appear only for
  `MediaKind::Show`. Deleting a show deletes its seasons.
- **Show status:** set separately from its seasons and never calculated from them (D-19).
- **Statuses:** rows in a table, never a Rust enum of statuses, so the set can grow. Each row has one
  of the five categories, which can be a Rust enum, and each category's labels start as:

| Category  | Movie and show | Book        | Game        |
| --------- | -------------- | ----------- | ----------- |
| `planned` | To watch       | To read     | To play     |
| `active`  | In progress    | In progress | In progress |
| `paused`  | On hold        | On hold     | On hold     |
| `done`    | Watched        | Read        | Played      |
| `dropped` | Dropped        | Dropped     | Dropped     |

- **Release dates:** `release_year` and `release_date` are both optional. Sort by year, with unknown
  years last. Null means unknown, not unreleased.
- **Lists:** membership is a join table with a `position` column, which holds the manual order.
  Sorting by title or year is a view over the list and never changes `position`.
- **Tags:** two join tables, one for items and one for lists, so both keep real foreign keys.
- **Deletes:** final, after a confirmation in the UI. Memberships go with `ON DELETE CASCADE`, which
  needs a test, because it silently does nothing if the foreign key pragma is off.
- **Timestamps:** ISO-8601 UTC text ending in `Z`, shown in local time by the UI.
- **`finished_at`:** record it from the first version. Statistics are out of scope, but they can't
  be recovered for items finished before the column existed.
- **Source data (D-12):** store each item's source and external ID, and keep the user's own fields,
  such as status and notes, separate from what a source provided. Refresh TMDB data in the
  background before it is six months old.
- **Settings (D-14):** a `settings` table holds preferences such as the theme and where the window
  was closed, with the monitor's identity, because positions of monitors with different scaling
  overlap. API keys a user enters never go in the database or a file; they live in Windows
  Credential Manager (D-32). An older `api-keys.json` is moved there at startup and deleted.
- **Units in names:** `runtime_minutes`, `page_count`, `season_number`. Never a bare `length` or
  `size`.

## Network

- Only metadata lookups, covers and the update check use the network, all from `core`. The update
  check (D-43, `core::updates`) reads GitHub's latest release over HTTPS and opens a fixed address.
  TVmaze and Open Library are called directly. TMDB and IGDB go through the Loregalia relay, unless the user entered their own TMDB
  key, which calls TMDB directly.
- One trait, with one implementation per source, chosen by `MediaKind`. No API's field names travel
  beyond its provider module.
- Read, then write: a function in `core` that does both runs in `Database::transaction`, which
  cannot be nested.
- Overlapping changes: a reload that arrives while another is running is not shown, and one more runs
  after the last (`Reloads` in `viewport.rs`), so an older result never replaces a newer one.
- Exports are written to a `.partial` file beside the target and renamed, so a failed save keeps the
  older file. The library in use is never a valid target (`core::export`).
- Restoring (D-44, `core::restore`) copies the backup to a staged file, migrates and reads it there,
  and only then replaces the rows of every table except `settings`. The chosen file is opened
  read-only. The library is locked before its copy is made, so no change can fall between the two.
  **A new table must be added to `REPLACE_CONTENTS`**; a test fails until it is.
- Every request has a timeout, 3 seconds to connect, and one retry if it never got through (D-38). Debounce search-as-you-type, respect each source's rate limit, and
  bound every cache.
- Never build a URL from unchecked input. Choose the source by enum and pass values as parameters.
- Save each API's real response as a fixture the first time you call it. Tests never use the network.
- Missing details, stale TMDB data and, weekly, what may still get a date (D-42) refresh in one
  background loop in `metadata_view.rs`, paced by `REFRESH_PACE` (D-36). An item its source no
  longer has is marked, so it is not asked for again. A 404 from the relay's address counts only
  when the relay says `not_found` itself. Any other 404, such as one from the tunnel, means the
  relay is unavailable.
- Cover addresses are checked in `core::images` before any request (D-37).
- Text from a source is turned into plain text in `core::text` before it is stored.
- Remote covers through `img()` need an HTTP client installed with `cx.set_http_client(...)`. Native
  builds fail every request until one is set.
- Covers are cached in the data folder's `covers` folder, capped at 200 MB with the oldest removed
  first. TMDB covers are fetched again after 150 days and never kept past 180. Covers of deleted
  items are removed at startup (D-34). Requests share one pooled connection per host, and at most 8
  covers download at once.

## Relay

It serves TMDB and IGDB search and details (D-11, D-24). Its configuration, endpoints and
cache are in `crates/relay/README.md`. It runs on the owner's server at home for now, and moves to a VPS
if the app grows (D-26). Its code lives in `crates/relay` (D-27), and it ships as its own binary,
deployed separately from the app.

- **Relay only:** it forwards search and details for TMDB and IGDB, and nothing else, so it cannot
  be used as a general proxy for the project's keys.
- **Keys:** they live in the server's configuration, never in the repo, the app or a log.
- **A stable address:** the app reaches the relay by a domain name over HTTPS, never by an IP
  address, so moving it to a VPS needs no app update.
- **Public by design:** a desktop app cannot hide a password, so anyone can call the relay. Narrow
  endpoints and per-client rate limits are the protection. IGDB's 4 requests per second is shared by
  every user, so the relay queues calls to each source and makes one call for identical searches
  that arrive together. Its limit per client counts an IPv6 home network as one client.
- **Cache within each source's limits:** searches for 7 days and details for 30 days. TMDB allows six
  months; IGDB allows storing (D-33), but removes a replaced image after 30 days, so details that
  hold a cover URL stay within that (`METADATA.md`).
- **No personal data:** cache results by search text only, never with who searched, and keep IP
  addresses only as long as rate limiting needs them. Say so in the app's privacy note. Its log
  holds errors, never searches, IDs or addresses.
- **It keeps answering (D-52):** a panic ends one request, not the server. A broken cache is a
  slower relay, not a failed one. A lookup finishes and is cached even when the app has stopped
  waiting. `/healthz` answers 503 while a source rejects its key.
- **The app works without it:** saved items, hand entry, TVmaze and Open Library keep working when
  the relay is down, and a user's own keys skip it entirely.
- **AniDB later:** when anime moves to AniDB (D-28), the relay holds the registered client, caches
  results and the daily title dump, and keeps to AniDB's limits for every user at once.
- **Deploying is a human task:** agents build and test it against saved responses only.
- **Sync is separate:** sync across devices stays out of scope (`PRODUCT.md`). If it comes later,
  build it as its own service, so the relay stays small and the app stays usable offline.

## Failure

- A release build of the app uses `panic = "abort"`, so a panic closes the window with no message.
  Return `Result`, and show the failure in the UI. The relay's image is built with `unwind` instead.
- A failed save keeps the page and gives the form back. A failed first load offers another try.
- The installed app has no console, so it writes `loregalia.log` in the data folder.
- When another copy is running but cannot be reached, for example because it was started as
  administrator, the app says so and does not open the library.
- "No matches" and "the source did not answer" are different results and must look different.

## Verification limits

- `cargo xtask gate` proves formatting, lints, logic and simulated UI behavior. It also checks the
  project rules themselves: that the lints are in place, and that nothing switches one off.
- The release workflow starts the built app once and waits for it to open a new library.
- Neither checks pixels, fonts, the installer, or Windows integration. Those
  need a person running the release build on Windows.
- `gpui-kit` runs its own pixel tests only on macOS and Linux, because its pinned platform crate has
  no Windows headless renderer.

## Dependencies

`gpui-kit` is pre-1.0 and changes often, so it is pinned to an exact version. Upgrade it on its own
branch, because releases can include breaking changes.

`crates/core` may also use `rusqlite` (D-01), `uuid`, and `ureq`, `serde` and `serde_json` (D-22).
Tests may use `tempfile` (D-23). `crates/app` may use `interprocess` to detect a second launch
(D-18). On Windows, `crates/core` uses `keyring-core` and `windows-native-keyring-store`, the
parts of the `keyring` project, for user API keys (D-32). The relay uses `axum` and `tokio`,
plus `core`'s `rusqlite`, `serde` and `serde_json`. Shared versions live in the workspace
`Cargo.toml`. Any other dependency needs a human's approval first.
