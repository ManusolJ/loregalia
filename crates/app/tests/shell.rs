use gpui_kit::http_client::{AsyncBody, FakeHttpClient, HttpClient, Response};
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Context, Pixels, Point, Result, Role, Size,
    TestAppContext, Window, WindowBounds, WindowOptions, px, size,
};
use loregalia_app::shell::{
    MetadataDetails, MetadataSearch, MetadataSeasons, REFRESH_PACE, Shell, UpdateCheck,
};
use loregalia_app::startup::StorageState;
use loregalia_app::theme;
use loregalia_core::{
    Database, Error, Result as CoreResult,
    details::{Details, NextSeason},
    export, items, keys, list_items, lists,
    media::MediaKind,
    providers::{Candidate, Source},
    seasons, settings, tags,
    updates::{self, Version},
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

fn open_window(
    cx: &mut TestAppContext,
    window_size: Size<Pixels>,
    choice: settings::Theme,
    client: Option<Arc<dyn HttpClient>>,
    build: impl FnOnce(&mut Context<Shell>) -> Shell,
) -> Result<AnyWindowHandle> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        loregalia_app::shell::bind_keys(cx);
        theme::apply_choice(choice, cx);
        if let Some(client) = client {
            cx.set_http_client(client);
        }

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: window_size,
            })),
            ..Default::default()
        };
        let (window, _) = gpui_kit::open_window(options, cx, |_, cx| cx.new(build))?;

        Ok(window)
    })
}

fn open_shell(
    cx: &mut TestAppContext,
    window_size: Size<Pixels>,
    storage: StorageState,
    log_path: Option<PathBuf>,
) -> Result<AnyWindowHandle> {
    open_window(cx, window_size, settings::Theme::Dark, None, |cx| {
        offline(Shell::new(
            storage,
            log_path,
            settings::Theme::Dark,
            memory_secrets(),
            cx,
        ))
    })
}

fn offline(mut shell: Shell) -> Shell {
    shell.use_details(Arc::new(|_, _| Err(Error::ConnectionFailed)));
    shell.use_seasons(Arc::new(|_| Err(Error::ConnectionFailed)));
    shell
}

fn memory_secrets() -> Arc<dyn keys::SecretStore> {
    Arc::new(keys::MemoryStore::default())
}

fn open_shell_with_secrets(
    cx: &mut TestAppContext,
    storage: StorageState,
    secrets: Arc<dyn keys::SecretStore>,
) -> Result<AnyWindowHandle> {
    open_window(
        cx,
        size(px(1280.0), px(800.0)),
        settings::Theme::Dark,
        None,
        |cx| {
            offline(Shell::new(
                storage,
                None,
                settings::Theme::Dark,
                secrets,
                cx,
            ))
        },
    )
}

fn open_shell_with_search(
    cx: &mut TestAppContext,
    window_size: Size<Pixels>,
    storage: StorageState,
    log_path: Option<PathBuf>,
    search: MetadataSearch,
) -> Result<AnyWindowHandle> {
    open_window(cx, window_size, settings::Theme::Dark, None, |cx| {
        offline(Shell::new_with_search(
            storage,
            log_path,
            settings::Theme::Dark,
            search,
            cx,
        ))
    })
}

fn open_shell_with_theme(
    cx: &mut TestAppContext,
    window_size: Size<Pixels>,
    storage: StorageState,
    choice: settings::Theme,
) -> Result<AnyWindowHandle> {
    open_window(cx, window_size, choice, None, |cx| {
        offline(Shell::new(storage, None, choice, memory_secrets(), cx))
    })
}

fn open_shell_with_services(
    cx: &mut TestAppContext,
    window_size: Size<Pixels>,
    storage: StorageState,
    search: MetadataSearch,
    details: MetadataDetails,
) -> Result<AnyWindowHandle> {
    open_window(cx, window_size, settings::Theme::Dark, None, |cx| {
        Shell::new_with_services(storage, None, settings::Theme::Dark, search, details, cx)
    })
}

fn open_shell_with_http(
    cx: &mut TestAppContext,
    window_size: Size<Pixels>,
    storage: StorageState,
    client: Arc<dyn HttpClient>,
) -> Result<AnyWindowHandle> {
    open_window(cx, window_size, settings::Theme::Dark, Some(client), |cx| {
        offline(Shell::new(
            storage,
            None,
            settings::Theme::Dark,
            memory_secrets(),
            cx,
        ))
    })
}

const TINY_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1,
    1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn found_show() -> Candidate {
    Candidate {
        source: Source::TvMaze,
        external_id: "42".to_owned(),
        title: "Dark".to_owned(),
        release_year: Some(2017),
        cover_url: Some("https://example.test/dark.jpg".to_owned()),
        details: None,
        edition: None,
    }
}

fn found_book() -> Candidate {
    Candidate {
        source: Source::OpenLibrary,
        external_id: "OL20893680W".to_owned(),
        title: "Piranesi".to_owned(),
        release_year: Some(2020),
        cover_url: Some(
            "https://covers.openlibrary.org/b/id/10226290-M.jpg?default=false".to_owned(),
        ),
        details: None,
        edition: None,
    }
}

fn found_movie() -> Candidate {
    Candidate {
        source: Source::Tmdb,
        external_id: "438631".to_owned(),
        title: "Dune".to_owned(),
        release_year: Some(2021),
        cover_url: Some(
            "https://image.tmdb.org/t/p/w342/v1tRXZ4JtD2Iv6fjkPvT4GiwslV.jpg".to_owned(),
        ),
        details: None,
        edition: None,
    }
}

fn found_game() -> Candidate {
    Candidate {
        source: Source::Igdb,
        external_id: "11737".to_owned(),
        title: "Outer Wilds".to_owned(),
        release_year: Some(2019),
        cover_url: Some(
            "https://images.igdb.com/igdb/image/upload/t_cover_big/co65ac.jpg".to_owned(),
        ),
        details: None,
        edition: None,
    }
}

fn refreshed_movie() -> Candidate {
    Candidate {
        source: Source::Tmdb,
        external_id: "438631".to_owned(),
        title: "Dune: Part One".to_owned(),
        release_year: Some(2021),
        cover_url: Some("https://image.tmdb.org/t/p/w342/refreshed.jpg".to_owned()),
        details: None,
        edition: None,
    }
}

fn ready(temporary: &TempDir) -> StorageState {
    StorageState::Ready(temporary.path().join("loregalia.db"))
}

fn seed_lists(path: &Path, names: &[&str]) -> CoreResult<Vec<lists::List>> {
    let database = Database::open(path)?;
    for name in names {
        lists::create(&database, name)?;
    }
    lists::all(&database)
}

fn seed_item(
    path: &Path,
    media_kind: MediaKind,
    title: &str,
    release_year: Option<i32>,
) -> CoreResult<items::Item> {
    let database = Database::open(path)?;
    items::create(&database, media_kind, title, release_year)
}

fn seed_cover_item(path: &Path, title: &str) -> CoreResult<items::Item> {
    let database = Database::open(path)?;
    let lookup = items::Lookup {
        source: Source::TvMaze,
        external_id: "42".to_owned(),
        title: title.to_owned(),
        release_year: Some(2017),
        cover_url: Some("https://example.test/dark.jpg".to_owned()),
    };
    items::create_from_lookup(&database, MediaKind::Show, title, Some(2017), &lookup)
}

fn add_membership(path: &Path, list_id: &str, item_id: &str) -> CoreResult<()> {
    let database = Database::open(path)?;
    list_items::add(&database, list_id, item_id)?;

    Ok(())
}

fn seed_tag(path: &Path, name: &str) -> CoreResult<tags::Tag> {
    let database = Database::open(path)?;
    tags::create(&database, name)
}

fn seed_season(path: &Path, show_id: &str, number: i32) -> CoreResult<seasons::Season> {
    let database = Database::open(path)?;
    seasons::create(&database, show_id, number)
}

#[gpui_kit::test]
fn wide_window_shows_the_full_sidebar_and_empty_state(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(1280.0), px(800.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert_eq!(window.find("sidebar").bounds().size.width, px(240.0));

        let empty_state = window.find("empty-state");
        assert!(empty_state.visible());
        assert_eq!(empty_state.role(), Some(Role::Status));
        assert_eq!(empty_state.label(), Some("Nothing planned yet"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn narrow_window_collapses_the_sidebar_to_a_rail(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(960.0), px(600.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert_eq!(window.find("sidebar").bounds().size.width, px(64.0));
        assert!(window.find("empty-state").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn storage_failure_is_shown_as_an_alert(cx: &mut TestAppContext) {
    let message = "Could not open the database: the disk is full";
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Failed(message.to_owned()),
        None,
    )
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let alert = window.find("storage-error");
        assert!(alert.visible());
        assert_eq!(alert.role(), Some(Role::Alert));
        assert_eq!(alert.label(), Some(message));
        assert!(window.try_find("empty-state").is_none());
        assert!(window.try_find("loading-state").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn loading_shows_before_the_list_load_finishes(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(1280.0), px(800.0)), ready(&temporary), None).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let loading = window.find("loading-state");
        assert!(loading.visible());
        assert_eq!(loading.role(), Some(Role::Status));
        assert_eq!(loading.label(), Some("Loading lists"));
        assert!(window.try_find("empty-state").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn empty_state_shows_after_the_load_finishes_empty(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(1280.0), px(800.0)), ready(&temporary), None).unwrap();

    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.find("empty-state").visible());
        assert!(window.try_find("loading-state").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn creating_a_list_writes_and_reads_it_back(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    {
        let database = Database::open(&path).unwrap();
        lists::create(&database, "Existing list").unwrap();
    }

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();

    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find_by_label("Existing list").visible());
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.click("create-list", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("list-editor").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "New list");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-list", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find_by_label("New list").visible());
    })
    .unwrap();

    let database = Database::open(&path).unwrap();
    let names: Vec<String> = lists::all(&database)
        .unwrap()
        .into_iter()
        .map(|list| list.name)
        .collect();
    assert_eq!(names, ["Existing list", "New list"]);
}

#[gpui_kit::test]
fn list_failures_are_shown_and_logged(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let database_path = temporary.path().join("loregalia.db");
    std::fs::create_dir_all(&database_path).unwrap();
    let log_path = temporary.path().join("loregalia.log");

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(database_path),
        Some(log_path.clone()),
    )
    .unwrap();

    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let alert = window.find("lists-error");
        assert!(alert.visible());
        assert_eq!(alert.role(), Some(Role::Alert));
    })
    .unwrap();

    let contents = std::fs::read_to_string(&log_path).unwrap();
    assert!(contents.contains("Could not read the library"));
}

#[gpui_kit::test]
fn a_failed_log_write_does_not_change_the_ui(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let database_path = temporary.path().join("loregalia.db");
    std::fs::create_dir_all(&database_path).unwrap();
    let log_path = temporary.path().join("loregalia.log");
    std::fs::create_dir_all(&log_path).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(database_path),
        Some(log_path.clone()),
    )
    .unwrap();

    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let alert = window.find("lists-error");
        assert!(alert.visible());
        assert_eq!(alert.role(), Some(Role::Alert));
        assert!(window.try_find("loading-state").is_none());
    })
    .unwrap();

    assert!(log_path.is_dir());
}

#[gpui_kit::test]
fn rail_shows_every_list_and_create_with_labels(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Watch later", "Reading", "Games"]).unwrap();

    let handle = open_shell(
        cx,
        size(px(960.0), px(600.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert_eq!(window.find("sidebar").bounds().size.width, px(64.0));
        assert!(window.find("lists").bounds().size.width >= px(32.0));
        assert_eq!(window.find("lists").role(), Some(Role::List));

        for list in &seeded {
            let row = window.find(format!("list-row-{}", list.id));
            assert!(row.visible());
            assert_eq!(row.role(), Some(Role::ListItem));
            assert_eq!(row.label(), Some(list.name.as_str()));

            let button = window.find(format!("list-button-{}", list.id));
            assert!(button.visible());
            assert_eq!(button.label(), Some(list.name.as_str()));
            assert_eq!(button.bounds().size, size(px(32.0), px(32.0)));
        }

        let first_top = window
            .find(format!("list-row-{}", seeded[0].id))
            .bounds()
            .origin
            .y;
        let second_top = window
            .find(format!("list-row-{}", seeded[1].id))
            .bounds()
            .origin
            .y;
        assert_eq!(second_top - first_top, px(34.0));

        let create = window.find("create-list");
        assert!(create.visible());
        assert_eq!(create.label(), Some("Create list"));
        assert_eq!(create.bounds().size, size(px(32.0), px(32.0)));
    })
    .unwrap();
}

#[gpui_kit::test]
fn creating_a_list_works_in_the_rail(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");

    let handle = open_shell(
        cx,
        size(px(960.0), px(600.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-list", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("list-editor").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "Weekend");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-list", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let created = lists::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].name, "Weekend");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("list-row-{}", created[0].id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn create_stays_reachable_with_fifty_lists(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let names: Vec<String> = (0..50).map(|index| format!("List {index}")).collect();
    let seeded: Vec<&str> = names.iter().map(String::as_str).collect();
    seed_lists(&path, &seeded).unwrap();

    let handle = open_shell(
        cx,
        size(px(960.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let create = window.find("create-list");
        assert!(create.visible());
        assert_eq!(create.bounds().size, size(px(32.0), px(32.0)));

        window.click("create-list", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("list-editor").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "New list");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-list", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let names: Vec<String> = lists::all(&Database::open(&path).unwrap())
        .unwrap()
        .into_iter()
        .map(|list| list.name)
        .collect();
    assert_eq!(names.len(), 51);
    assert_eq!(names.last().map(String::as_str), Some("New list"));
}

#[gpui_kit::test]
fn row_ids_come_from_the_list_id(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Watch later", "Reading", "Games"]).unwrap();

    let handle = open_shell(
        cx,
        size(px(960.0), px(600.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        for list in &seeded {
            assert!(window.find(format!("list-row-{}", list.id)).visible());
        }
        assert!(window.try_find("list-row-0").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn rail_list_selection_opens_the_list_actions(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Watchlist"]).unwrap();
    let list = &seeded[0];

    let handle = open_shell(
        cx,
        size(px(960.0), px(600.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-button-{}", list.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("list-panel").visible());
        window.click("delete-list", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("delete-confirmation").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn renaming_a_list_updates_the_sidebar_and_database(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Watchlist"]).unwrap();
    let list = &seeded[0];

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", list.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("list-panel").visible());
        window.click("rename-list", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("list-name-input").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "Weekend");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-list", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert_eq!(
            window.find(format!("list-button-{}", list.id)).label(),
            Some("Weekend")
        );
        assert_eq!(window.find("list-panel").label(), Some("Weekend"));
    })
    .unwrap();

    let stored = lists::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].id, list.id);
    assert_eq!(stored[0].name, "Weekend");
}

#[gpui_kit::test]
fn deleting_a_list_asks_for_confirmation(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Watchlist"]).unwrap();
    let list = &seeded[0];

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", list.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("delete-list", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("delete-confirmation").visible());
        assert!(window.find(format!("list-row-{}", list.id)).visible());
        window.click("cancel-delete", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("delete-confirmation").is_none());
        assert!(window.find(format!("list-row-{}", list.id)).visible());
        window.click("delete-list", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("confirm-delete", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(format!("list-row-{}", list.id)).is_none());
        assert!(window.find("empty-state").visible());
    })
    .unwrap();

    assert_eq!(
        lists::all(&Database::open(&path).unwrap()).unwrap(),
        Vec::new()
    );
}

#[gpui_kit::test]
fn adding_an_item_by_hand_shows_it(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
        window.render_frame(cx);
        window.click("item-title-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "Piranesi");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-book", cx);
        window.click("item-year-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "2020");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].media_kind, MediaKind::Book);
    assert_eq!(stored[0].title, "Piranesi");
    assert_eq!(stored[0].release_year, Some(2020));

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(format!("item-row-{}", stored[0].id)).label(),
            Some("Piranesi")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn editing_an_item_updates_it(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(1984)).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-edit-{}", item.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "Dune Messiah");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-book", cx);
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].id, item.id);
    assert_eq!(stored[0].title, "Dune Messiah");
    assert_eq!(stored[0].media_kind, MediaKind::Book);
    assert_eq!(stored[0].release_year, Some(1984));
}

#[gpui_kit::test]
fn searching_tvmaze_adds_the_chosen_show(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let search: MetadataSearch = Arc::new(|kind: MediaKind, query: &str| {
        if kind == MediaKind::Show && query == "dark" {
            Ok(vec![found_show()])
        } else {
            Ok(Vec::new())
        }
    });

    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-show", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dark");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("search-result-tvmaze-42").label(),
            Some("Dark (2017)")
        );
        window.click("search-result-tvmaze-42", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].media_kind, MediaKind::Show);
    assert_eq!(stored[0].title, "Dark");
    assert_eq!(stored[0].release_year, Some(2017));
    assert_eq!(stored[0].source.as_deref(), Some(Source::TvMaze.key()));
    assert_eq!(stored[0].external_id.as_deref(), Some("42"));
    assert_eq!(
        stored[0].cover_url.as_deref(),
        Some("https://example.test/dark.jpg")
    );
}

#[gpui_kit::test]
fn searching_open_library_adds_the_chosen_book(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let search: MetadataSearch = Arc::new(|kind: MediaKind, query: &str| {
        if kind == MediaKind::Book && query == "piranesi" {
            Ok(vec![found_book()])
        } else {
            Ok(Vec::new())
        }
    });

    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-book", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "piranesi");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("search-result-openlibrary-OL20893680W").label(),
            Some("Piranesi (2020)")
        );
        window.click("search-result-openlibrary-OL20893680W", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].media_kind, MediaKind::Book);
    assert_eq!(stored[0].title, "Piranesi");
    assert_eq!(stored[0].release_year, Some(2020));
    assert_eq!(stored[0].source.as_deref(), Some(Source::OpenLibrary.key()));
    assert_eq!(stored[0].external_id.as_deref(), Some("OL20893680W"));
    assert_eq!(
        stored[0].cover_url.as_deref(),
        Some("https://covers.openlibrary.org/b/id/10226290-M.jpg?default=false")
    );
}

#[gpui_kit::test]
fn searching_tmdb_adds_the_chosen_movie(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let search: MetadataSearch = Arc::new(|kind: MediaKind, query: &str| {
        if kind == MediaKind::Movie && query == "dune" {
            Ok(vec![found_movie()])
        } else {
            Ok(Vec::new())
        }
    });

    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-movie", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dune");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("search-result-tmdb-438631").label(),
            Some("Dune (2021)")
        );
        window.click("search-result-tmdb-438631", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].media_kind, MediaKind::Movie);
    assert_eq!(stored[0].title, "Dune");
    assert_eq!(stored[0].release_year, Some(2021));
    assert_eq!(stored[0].source.as_deref(), Some(Source::Tmdb.key()));
    assert_eq!(stored[0].external_id.as_deref(), Some("438631"));
    assert_eq!(
        stored[0].cover_url.as_deref(),
        Some("https://image.tmdb.org/t/p/w342/v1tRXZ4JtD2Iv6fjkPvT4GiwslV.jpg")
    );
    assert_eq!(
        stored[0].source_data,
        Some(items::SourceData {
            title: "Dune".to_owned(),
            release_year: Some(2021),
            cover_url: Some(
                "https://image.tmdb.org/t/p/w342/v1tRXZ4JtD2Iv6fjkPvT4GiwslV.jpg".to_owned()
            ),
            details: None,
        })
    );
    assert!(
        stored[0]
            .source_refreshed_at
            .as_deref()
            .is_some_and(|value| value.ends_with('Z'))
    );
}

#[gpui_kit::test]
fn searching_igdb_adds_the_chosen_game(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let search: MetadataSearch = Arc::new(|kind: MediaKind, query: &str| {
        if kind == MediaKind::Game && query == "outer wilds" {
            Ok(vec![found_game()])
        } else {
            Ok(Vec::new())
        }
    });

    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-game", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "outer wilds");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("search-result-igdb-11737").label(),
            Some("Outer Wilds (2019)")
        );
        window.click("search-result-igdb-11737", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].media_kind, MediaKind::Game);
    assert_eq!(stored[0].title, "Outer Wilds");
    assert_eq!(stored[0].release_year, Some(2019));
    assert_eq!(stored[0].source.as_deref(), Some(Source::Igdb.key()));
    assert_eq!(stored[0].external_id.as_deref(), Some("11737"));
    assert_eq!(
        stored[0].cover_url.as_deref(),
        Some("https://images.igdb.com/igdb/image/upload/t_cover_big/co65ac.jpg")
    );
}

#[gpui_kit::test]
fn a_stale_tmdb_item_refreshes_in_the_background(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let database = Database::open(&path).unwrap();
    let item = items::create_from_lookup(
        &database,
        MediaKind::Movie,
        "Dune",
        Some(2021),
        &items::Lookup {
            source: Source::Tmdb,
            external_id: "438631".to_owned(),
            title: "Dune".to_owned(),
            release_year: Some(2021),
            cover_url: Some("https://image.example/old.jpg".to_owned()),
        },
    )
    .unwrap();
    let old_data = item.source_data.clone().unwrap();
    items::apply_refresh(&database, &item.id, old_data, "2026-01-01T00:00:00.000Z").unwrap();
    drop(database);

    let search: MetadataSearch = Arc::new(|_, _| Ok(Vec::new()));
    let details: MetadataDetails = Arc::new(|source: Source, external_id: String| {
        if source == Source::Tmdb && external_id == "438631" {
            Ok(refreshed_movie())
        } else {
            Err(Error::HttpStatus { code: 500 })
        }
    });
    let handle = open_shell_with_services(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        search,
        details,
    )
    .unwrap();
    cx.run_until_parked();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].title, "Dune: Part One");
    assert_eq!(
        stored[0].cover_url.as_deref(),
        Some("https://image.tmdb.org/t/p/w342/refreshed.jpg")
    );
    assert_ne!(
        stored[0].source_refreshed_at.as_deref(),
        Some("2026-01-01T00:00:00.000Z")
    );

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(format!("item-row-{}", item.id)).label(),
            Some("Dune: Part One")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_empty_show_search_is_not_a_failure(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let search: MetadataSearch = Arc::new(|_, _| Ok(Vec::new()));
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        ready(&temporary),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-show", cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "zzz");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let empty = window.find("metadata-search-empty");
        assert!(empty.visible());
        assert_eq!(empty.role(), Some(Role::Status));
        assert_eq!(empty.label(), Some("No matches on TVmaze"));
        assert!(window.try_find("metadata-search-failed").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_failed_show_search_is_shown_as_an_alert(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let log_path = temporary.path().join("loregalia.log");
    let search: MetadataSearch = Arc::new(|_, _| Err(Error::ConnectionFailed));
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        ready(&temporary),
        Some(log_path.clone()),
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-show", cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "private-query-42");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let failed = window.find("metadata-search-failed");
        assert!(failed.visible());
        assert_eq!(failed.role(), Some(Role::Alert));
        assert_eq!(
            failed.label(),
            Some("Could not connect to TVmaze. Check your internet connection and try again.")
        );
        assert!(window.try_find("metadata-search-empty").is_none());
    })
    .unwrap();

    let contents = std::fs::read_to_string(&log_path).unwrap();
    assert!(contents.contains("Metadata search failed"));
    assert!(contents.contains("could not connect"));
    assert!(!contents.contains("private-query-42"));
}

#[gpui_kit::test]
fn a_rate_limited_search_names_the_rate_limit(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let search: MetadataSearch = Arc::new(|_, _| Err(Error::RateLimited));
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        ready(&temporary),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-show", cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dark");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let failed = window.find("metadata-search-failed");
        assert!(failed.visible());
        assert!(
            failed
                .label()
                .is_some_and(|label| label.contains("rate limiting"))
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_rejected_relay_search_does_not_blame_the_users_key(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let search: MetadataSearch = Arc::new(|_, _| Err(Error::Unauthorized));
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        ready(&temporary),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-movie", cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dune");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let failed = window.find("metadata-search-failed");
        assert!(failed.visible());
        assert_eq!(failed.role(), Some(Role::Alert));
        assert!(failed.label().is_some_and(|label| {
            label.starts_with("The Loregalia service could not sign in to TMDB.")
        }));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_show_already_in_the_library_cannot_be_added_twice(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let lookup = items::Lookup {
        source: Source::TvMaze,
        external_id: "42".to_owned(),
        title: "Dark".to_owned(),
        release_year: Some(2017),
        cover_url: None,
    };
    items::create_from_lookup(
        &Database::open(&path).unwrap(),
        MediaKind::Show,
        "Dark",
        Some(2017),
        &lookup,
    )
    .unwrap();
    let search: MetadataSearch = Arc::new(|_, _| Ok(vec![found_show()]));
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-show", cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dark");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let result = window.find("search-result-tvmaze-42");
        assert!(result.visible());
        assert_eq!(result.label(), Some("Dark (2017) (already added)"));
        assert_eq!(result.disabled(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_metadata_search_appears_for_new_items_but_not_when_editing(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Show, "Dark", Some(2017)).unwrap();
    let search: MetadataSearch = Arc::new(|_, _| Ok(vec![found_show()]));
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("metadata-search").visible());
        window.click("item-kind-show", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("metadata-search").visible());
        assert_eq!(window.find("search-metadata").disabled(), Some(true));
        window.click("item-kind-book", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("metadata-search").visible());
        window.click("item-kind-movie", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("metadata-search").visible());
        window.click("item-kind-game", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("metadata-search").visible());
        window.click("cancel-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-edit-{}", item.id), cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
        assert!(window.try_find("metadata-search").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn switching_away_from_shows_clears_the_lookup(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let search: MetadataSearch = Arc::new(|_, _| Ok(vec![found_show()]));
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-show", cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dark");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-result-tvmaze-42", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-game", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("metadata-search").visible());
        assert!(window.try_find("metadata-search-results").is_none());
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].media_kind, MediaKind::Game);
    assert_eq!(stored[0].title, "Dark");
    assert_eq!(stored[0].source, None);
    assert_eq!(stored[0].external_id, None);
    assert_eq!(stored[0].cover_url, None);
}

#[gpui_kit::test]
fn a_hand_typed_duplicate_warns_but_can_be_saved(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Movie, "Dune", Some(1984)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
        window.render_frame(cx);
        window.click("item-title-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dune");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let warning = window.find("item-duplicate-warning");
        assert!(warning.visible());
        assert_eq!(warning.role(), Some(Role::Alert));
        assert_eq!(
            warning.label(),
            Some(r#""Dune" is already in your library. You can still save it."#)
        );
        assert_eq!(window.find("save-item").label(), Some("Save anyway"));
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 2);
    assert!(
        stored
            .iter()
            .all(|item| item.media_kind == MediaKind::Movie)
    );
    assert!(
        stored
            .iter()
            .all(|item| item.title.eq_ignore_ascii_case("dune"))
    );
}

#[gpui_kit::test]
fn a_duplicate_of_another_media_kind_does_not_warn(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Book, "Dune", Some(1965)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "Dune");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.try_find("item-duplicate-warning").is_none());
        assert_eq!(window.find("save-item").label(), Some("Save"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_duplicate_warning_tracks_the_selected_kind(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Movie, "Dune", Some(1984)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
        window.render_frame(cx);
        window.click("item-title-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "Dune");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("item-duplicate-warning").visible());
        window.click("item-kind-book", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("item-duplicate-warning").is_none());
        window.click("item-kind-movie", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("item-duplicate-warning").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_looked_up_show_does_not_warn_about_the_same_hand_typed_title(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Show, "Dark", Some(2017)).unwrap();
    let search: MetadataSearch = Arc::new(|_, _| Ok(vec![found_show()]));
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-show", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dark");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-metadata", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-result-tvmaze-42", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.try_find("item-duplicate-warning").is_none());
        assert_eq!(window.find("save-item").label(), Some("Save"));
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0].source, None);
    assert_eq!(stored[1].source.as_deref(), Some(Source::TvMaze.key()));
    assert!(stored.iter().all(|item| item.title == "Dark"));
}

#[gpui_kit::test]
fn the_image_http_client_fetches_a_cover(cx: &mut TestAppContext) {
    use gpui_kit::http_client::{Method, Request, StatusCode};
    use loregalia_app::http::ImageHttpClient;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0_u8; 1024];
        let _ = stream.read(&mut request);
        let _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nPNG!");
    });

    let client = ImageHttpClient::with_download(
        cx.background_executor.clone(),
        Arc::new(loregalia_core::images::download),
    );
    let request = Request::builder()
        .method(Method::GET)
        .uri(format!("http://{address}/cover.png"))
        .body(AsyncBody::default())
        .unwrap();
    let result = Arc::new(Mutex::new(None));
    let slot = result.clone();
    cx.background_executor
        .spawn(async move {
            *slot.lock().unwrap() = Some(client.send(request).await);
        })
        .detach();
    cx.run_until_parked();

    let response = result
        .lock()
        .unwrap()
        .take()
        .expect("the image request did not finish")
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[gpui_kit::test]
fn an_item_cover_loads_into_the_row(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_cover_item(&path, "Dark").unwrap();
    let client = FakeHttpClient::create(|_| async {
        Ok(Response::builder()
            .status(200)
            .body(AsyncBody::from(TINY_PNG.to_vec()))
            .unwrap())
    });

    let handle = open_shell_with_http(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        client,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let cover = window.find(format!("cover-{}", item.id));
        assert!(cover.visible());
        assert_eq!(cover.role(), Some(Role::Image));
        assert_eq!(cover.label(), Some("Cover for Dark"));
        assert!(window.find(format!("cover-image-{}", item.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_item_without_a_cover_shows_the_fallback_tile(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Book, "Piranesi", Some(2020)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.find(format!("cover-fallback-{}", item.id)).visible());
        assert!(
            window
                .try_find(format!("cover-image-{}", item.id))
                .is_none()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_failed_cover_keeps_the_fallback_tile(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_cover_item(&path, "Dark").unwrap();
    let client = FakeHttpClient::create(|_| async {
        Ok(Response::builder()
            .status(404)
            .body(AsyncBody::default())
            .unwrap())
    });

    let handle = open_shell_with_http(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        client,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.find(format!("cover-fallback-{}", item.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn item_rows_show_the_status_chip(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let chip = window.find(format!("item-status-{}", item.id));
        assert!(chip.visible());
        assert_eq!(chip.label(), Some("To watch"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_saved_status_is_shown_after_reopening(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Book, "Piranesi", Some(2020)).unwrap();
    {
        let database = Database::open(&path).unwrap();
        items::set_status(&database, &item.id, "book-done").unwrap();
    }

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert_eq!(
            window.find(format!("item-status-{}", item.id)).label(),
            Some("Read")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn changing_an_items_status_updates_the_chip_and_database(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-status-{}", item.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find(format!("item-status-{}-movie-done", item.id))
                .visible()
        );
        window.click(format!("item-status-{}-movie-done", item.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert_eq!(
            window.find(format!("item-status-{}", item.id)).label(),
            Some("Watched")
        );
    })
    .unwrap();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored[0].status_id, "movie-done");
    assert!(stored[0].finished_at.is_some());
}

#[gpui_kit::test]
fn the_status_picker_offers_only_the_items_media_kind(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Book, "Piranesi", Some(2020)).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-status-{}", item.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.find(format!("status-picker-{}", item.id)).visible());
        assert_eq!(
            window
                .find(format!("item-status-{}-book-planned", item.id))
                .label(),
            Some("To read")
        );
        assert_eq!(
            window
                .find(format!("item-status-{}-book-done", item.id))
                .label(),
            Some("Read")
        );
        assert!(
            window
                .try_find(format!("item-status-{}-movie-done", item.id))
                .is_none()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn closing_the_detail_panel_hides_its_status_picker(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Game, "Outer Wilds", None).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("detail-panel").visible());
        assert!(window.find(format!("status-picker-{}", item.id)).visible());
        assert_eq!(window.find("detail-title").label(), Some("Outer Wilds"));
        window.click("detail-close", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("detail-panel").is_none());
        assert!(
            window
                .try_find(format!("status-picker-{}", item.id))
                .is_none()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn deleting_an_item_asks_for_confirmation(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Game, "Outer Wilds", None).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-delete-{}", item.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("item-delete-confirmation").visible());
        window.click("cancel-item-delete", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("item-delete-confirmation").is_none());
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-delete-{}", item.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("confirm-item-delete", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(format!("item-row-{}", item.id)).is_none());
        assert!(window.find("empty-state").visible());
    })
    .unwrap();

    assert_eq!(
        items::all(&Database::open(&path).unwrap()).unwrap(),
        Vec::new()
    );
}

#[gpui_kit::test]
fn selecting_a_list_shows_only_its_items_in_order(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue", "Other"]).unwrap();
    let first = seed_item(&path, MediaKind::Movie, "First", None).unwrap();
    let second = seed_item(&path, MediaKind::Book, "Second", None).unwrap();
    let outside = seed_item(&path, MediaKind::Game, "Outside", None).unwrap();
    add_membership(&path, &seeded[0].id, &first.id).unwrap();
    add_membership(&path, &seeded[0].id, &second.id).unwrap();
    add_membership(&path, &seeded[1].id, &outside.id).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert_eq!(window.find("list-panel").role(), Some(Role::Region));
        assert!(window.find(format!("item-row-{}", first.id)).visible());
        assert!(window.find(format!("item-row-{}", second.id)).visible());
        assert!(
            window
                .try_find(format!("item-row-{}", outside.id))
                .is_none()
        );

        let first_top = window
            .find(format!("item-row-{}", first.id))
            .bounds()
            .origin
            .y;
        let second_top = window
            .find(format!("item-row-{}", second.id))
            .bounds()
            .origin
            .y;
        assert!(first_top < second_top);
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_empty_list_shows_its_own_empty_state(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let empty = window.find("list-empty");
        assert!(empty.visible());
        assert_eq!(empty.label(), Some("No items in this list yet"));
        assert!(window.try_find("empty-state").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn adding_an_existing_item_to_a_list_writes_it(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-existing-item", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.find("add-picker").visible());
        window.click(format!("add-to-list-{}", item.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", item.id)).visible());
    })
    .unwrap();

    let stored = list_items::all(&Database::open(&path).unwrap(), &seeded[0].id).unwrap();
    assert_eq!(stored, vec![item]);
}

#[gpui_kit::test]
fn the_add_picker_skips_items_already_in_the_list(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();
    let inside = seed_item(&path, MediaKind::Movie, "Inside", None).unwrap();
    let outside = seed_item(&path, MediaKind::Book, "Outside", None).unwrap();
    add_membership(&path, &seeded[0].id, &inside.id).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-existing-item", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(
            window
                .try_find(format!("add-to-list-{}", inside.id))
                .is_none()
        );
        assert!(window.find(format!("add-to-list-{}", outside.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn removing_an_item_from_a_list_keeps_the_item(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();
    let item = seed_item(&path, MediaKind::Game, "Outer Wilds", None).unwrap();
    add_membership(&path, &seeded[0].id, &item.id).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("remove-from-list-{}", item.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.try_find(format!("item-row-{}", item.id)).is_none());
        assert!(window.find("list-empty").visible());
    })
    .unwrap();

    let database = Database::open(&path).unwrap();
    assert_eq!(
        list_items::all(&database, &seeded[0].id).unwrap(),
        Vec::new()
    );
    assert_eq!(items::all(&database).unwrap(), vec![item]);
}

#[gpui_kit::test]
fn moving_a_list_item_down_changes_the_order(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();
    let first = seed_item(&path, MediaKind::Movie, "First", None).unwrap();
    let second = seed_item(&path, MediaKind::Book, "Second", None).unwrap();
    add_membership(&path, &seeded[0].id, &first.id).unwrap();
    add_membership(&path, &seeded[0].id, &second.id).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("move-down-{}", first.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let first_top = window
            .find(format!("item-row-{}", first.id))
            .bounds()
            .origin
            .y;
        let second_top = window
            .find(format!("item-row-{}", second.id))
            .bounds()
            .origin
            .y;
        assert!(second_top < first_top);
    })
    .unwrap();

    let stored: Vec<String> = list_items::all(&Database::open(&path).unwrap(), &seeded[0].id)
        .unwrap()
        .into_iter()
        .map(|item| item.title)
        .collect();
    assert_eq!(stored, ["Second", "First"]);
}

#[gpui_kit::test]
fn moving_a_list_item_up_changes_the_order(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();
    let first = seed_item(&path, MediaKind::Movie, "First", None).unwrap();
    let second = seed_item(&path, MediaKind::Book, "Second", None).unwrap();
    let third = seed_item(&path, MediaKind::Game, "Third", None).unwrap();
    add_membership(&path, &seeded[0].id, &first.id).unwrap();
    add_membership(&path, &seeded[0].id, &second.id).unwrap();
    add_membership(&path, &seeded[0].id, &third.id).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("move-up-{}", third.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored: Vec<String> = list_items::all(&Database::open(&path).unwrap(), &seeded[0].id)
        .unwrap()
        .into_iter()
        .map(|item| item.title)
        .collect();
    assert_eq!(stored, ["First", "Third", "Second"]);
}

#[gpui_kit::test]
fn list_item_move_buttons_stop_at_the_edges(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();
    let first = seed_item(&path, MediaKind::Movie, "First", None).unwrap();
    let second = seed_item(&path, MediaKind::Book, "Second", None).unwrap();
    add_membership(&path, &seeded[0].id, &first.id).unwrap();
    add_membership(&path, &seeded[0].id, &second.id).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("move-up-{}", first.id)).visible());
        assert!(window.find(format!("move-down-{}", second.id)).visible());
        window.click(format!("move-up-{}", first.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("move-down-{}", second.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored: Vec<String> = list_items::all(&Database::open(&path).unwrap(), &seeded[0].id)
        .unwrap()
        .into_iter()
        .map(|item| item.title)
        .collect();
    assert_eq!(stored, ["First", "Second"]);
}

#[gpui_kit::test]
fn editing_an_item_from_a_list_returns_to_the_list(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(1984)).unwrap();
    add_membership(&path, &seeded[0].id, &item.id).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-edit-{}", item.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "Dune Messiah");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.find("list-panel").visible());
        assert_eq!(
            window.find(format!("item-row-{}", item.id)).label(),
            Some("Dune Messiah")
        );
    })
    .unwrap();

    let stored = list_items::all(&Database::open(&path).unwrap(), &seeded[0].id).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].title, "Dune Messiah");
}

#[gpui_kit::test]
fn creating_an_item_from_a_list_adds_it_to_that_list(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
        window.render_frame(cx);
        window.click("item-title-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "Piranesi");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = list_items::all(&Database::open(&path).unwrap(), &seeded[0].id).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].title, "Piranesi");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", stored[0].id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn adding_a_tag_to_an_item_shows_a_chip(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-tags-{}", item.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("tag-picker").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "Sci-Fi");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-tag", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = tags::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].name, "Sci-Fi");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let chip = window.find(format!("item-tag-{}-{}", item.id, stored[0].id));
        assert!(chip.visible());
        assert_eq!(chip.label(), Some("Sci-Fi"));
    })
    .unwrap();

    let attached = tags::for_item(&Database::open(&path).unwrap(), &item.id).unwrap();
    assert_eq!(attached, stored);
}

#[gpui_kit::test]
fn creating_a_tag_on_a_list_attaches_it(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("list-tags", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "Weekend");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-tag", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = tags::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let chip = window.find(format!("list-tag-{}-{}", seeded[0].id, stored[0].id));
        assert!(chip.visible());
        assert_eq!(chip.label(), Some("Weekend"));
    })
    .unwrap();

    let attached = tags::for_list(&Database::open(&path).unwrap(), &seeded[0].id).unwrap();
    assert_eq!(attached, stored);
}

#[gpui_kit::test]
fn toggling_an_existing_tag_on_an_item_attaches_and_detaches_it(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Book, "Piranesi", None).unwrap();
    let tag = seed_tag(&path, "Favourite").unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-tags-{}", item.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("tag-toggle-{}", tag.id)).visible());
        window.click(format!("tag-toggle-{}", tag.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find(format!("item-tag-{}-{}", item.id, tag.id))
                .visible()
        );
        window.click(format!("tag-toggle-{}", tag.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find(format!("item-tag-{}-{}", item.id, tag.id))
                .is_none()
        );
    })
    .unwrap();

    let attached = tags::for_item(&Database::open(&path).unwrap(), &item.id).unwrap();
    assert!(attached.is_empty());
}

#[gpui_kit::test]
fn a_tag_can_be_shared_by_an_item_and_a_list(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let tag = seed_tag(&path, "Sci-Fi").unwrap();
    add_membership(&path, &seeded[0].id, &item.id).unwrap();
    {
        let database = Database::open(&path).unwrap();
        tags::attach_to_item(&database, &item.id, &tag.id).unwrap();
    }

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("list-tags", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("tag-toggle-{}", tag.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(
            window
                .find(format!("item-tag-{}-{}", item.id, tag.id))
                .visible()
        );
        assert!(
            window
                .find(format!("list-tag-{}-{}", seeded[0].id, tag.id))
                .visible()
        );
    })
    .unwrap();

    let database = Database::open(&path).unwrap();
    assert_eq!(
        tags::for_item(&database, &item.id).unwrap(),
        vec![tag.clone()]
    );
    assert_eq!(tags::for_list(&database, &seeded[0].id).unwrap(), vec![tag]);
}

#[gpui_kit::test]
fn clicking_about_shows_the_credits(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(1280.0), px(800.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("about-button", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let screen = window.find("about-screen");
        assert!(screen.visible());
        assert_eq!(screen.label(), Some("About Loregalia"));

        let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
        assert_eq!(window.find("about-version").label(), Some(version.as_str()));
        assert!(window.find("about-tvmaze").visible());
        assert!(window.find("tvmaze-link").visible());
        assert!(window.find("about-tmdb").visible());
        assert_eq!(
            window.find("about-tmdb").label(),
            Some("This application uses TMDB and the TMDB APIs but is not endorsed, certified, or otherwise approved by TMDB")
        );
        assert!(window.find("tmdb-link").visible());
        assert!(window.find("about-openlibrary").visible());
        assert!(window.find("openlibrary-link").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn selecting_a_list_leaves_the_about_screen(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("about-button", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("about-screen").visible());
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.try_find("about-screen").is_none());
        assert!(window.find("list-panel").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_about_button_is_reachable_in_the_rail(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(960.0), px(600.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let button = window.find("about-button");
        assert!(button.visible());
        assert_eq!(button.label(), Some("About"));
        window.click("about-button", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("about-screen").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_settings_screen_offers_every_theme(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(1280.0), px(800.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-button", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let screen = window.find("settings-screen");
        assert!(screen.visible());
        assert_eq!(screen.label(), Some("Settings, Dark theme"));
        assert!(window.find("theme-dark").visible());
        assert!(window.find("theme-light").visible());
        assert!(window.find("theme-system").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn selecting_the_light_theme_applies_and_saves(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-button", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("theme-light", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let palette = cx.update(|cx| *cx.global::<theme::Palette>());
    assert_eq!(palette, theme::LIGHT);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-screen").label(),
            Some("Settings, Light theme")
        );
    })
    .unwrap();

    let database = Database::open(&path).unwrap();
    assert_eq!(settings::theme(&database).unwrap(), settings::Theme::Light);
}

#[gpui_kit::test]
fn selecting_the_system_theme_persists_it(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-button", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("theme-system", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-screen").label(),
            Some("Settings, System theme")
        );
    })
    .unwrap();

    let database = Database::open(&path).unwrap();
    assert_eq!(settings::theme(&database).unwrap(), settings::Theme::System);
}

#[gpui_kit::test]
fn a_failed_theme_save_is_shown(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-button", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("theme-light", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let error = window.find("settings-error");
        assert!(error.visible());
        assert_eq!(error.role(), Some(Role::Alert));
        assert!(
            error
                .label()
                .is_some_and(|label| label.contains("Could not save the theme"))
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_saved_theme_opens_in_the_shell(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let database = Database::open(&path).unwrap();
    settings::set_theme(&database, settings::Theme::Light).unwrap();
    drop(database);

    let handle = open_shell_with_theme(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        settings::Theme::Light,
    )
    .unwrap();
    cx.run_until_parked();

    let palette = cx.update(|cx| *cx.global::<theme::Palette>());
    assert_eq!(palette, theme::LIGHT);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-button", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-screen").label(),
            Some("Settings, Light theme")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_settings_button_is_reachable_in_the_rail(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(960.0), px(600.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let button = window.find("settings-button");
        assert!(button.visible());
        assert_eq!(button.label(), Some("Settings"));
        window.click("settings-button", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-screen").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn selecting_a_list_leaves_the_settings_screen(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-button", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-screen").visible());
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.try_find("settings-screen").is_none());
        assert!(window.find("list-panel").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_detail_of_a_show_offers_seasons_and_other_kinds_do_not(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", Some(2017)).unwrap();
    let movie = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        assert!(window.find(format!("item-seasons-{}", show.id)).visible());

        window.click(format!("item-row-{}", movie.id), cx);
        window.render_frame(cx);
        assert!(window.find("detail-panel").visible());
        assert!(
            window
                .try_find(format!("item-seasons-{}", movie.id))
                .is_none()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn adding_a_season_shows_it_with_a_status(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", Some(2017)).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        window.click(format!("item-seasons-{}", show.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("seasons-panel").visible());
        assert!(window.find("seasons-empty").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "1");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-season", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = seasons::all(&Database::open(&path).unwrap(), &show.id).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].season_number, 1);
    assert_eq!(stored[0].status_id, "show-planned");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let row = window.find(format!("season-{}", stored[0].id));
        assert!(row.visible());
        assert_eq!(row.label(), Some("Season 1"));
        assert_eq!(
            window
                .find(format!("season-status-{}", stored[0].id))
                .label(),
            Some("To watch")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn seasons_are_shown_in_number_order(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", Some(2017)).unwrap();
    let second = seed_season(&path, &show.id, 2).unwrap();
    let first = seed_season(&path, &show.id, 1).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        window.click(format!("item-seasons-{}", show.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let first_top = window
            .find(format!("season-{}", first.id))
            .bounds()
            .origin
            .y;
        let second_top = window
            .find(format!("season-{}", second.id))
            .bounds()
            .origin
            .y;
        assert!(first_top < second_top);
    })
    .unwrap();
}

#[gpui_kit::test]
fn changing_a_season_status_updates_the_chip(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", Some(2017)).unwrap();
    let season = seed_season(&path, &show.id, 1).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        window.click(format!("item-seasons-{}", show.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("season-status-{}", season.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find(format!("season-status-picker-{}", season.id))
                .visible()
        );
        window.click(format!("season-set-status-{}-show-done", season.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert_eq!(
            window.find(format!("season-status-{}", season.id)).label(),
            Some("Watched")
        );
    })
    .unwrap();

    let stored = seasons::all(&Database::open(&path).unwrap(), &show.id).unwrap();
    assert_eq!(stored[0].status_id, "show-done");
    assert!(stored[0].finished_at.is_some());
}

#[gpui_kit::test]
fn deleting_a_season_asks_for_confirmation(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", Some(2017)).unwrap();
    let season = seed_season(&path, &show.id, 1).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        window.click(format!("item-seasons-{}", show.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("season-delete-{}", season.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("season-delete-confirmation").visible());
        assert!(window.find(format!("season-{}", season.id)).visible());
        window.click("cancel-season-delete", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("season-delete-confirmation").is_none());
        window.click(format!("season-delete-{}", season.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("confirm-season-delete", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.try_find(format!("season-{}", season.id)).is_none());
        assert!(window.find("seasons-empty").visible());
    })
    .unwrap();

    assert!(
        seasons::all(&Database::open(&path).unwrap(), &show.id)
            .unwrap()
            .is_empty()
    );
}

#[gpui_kit::test]
fn sorting_a_list_changes_the_view_but_not_the_positions(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();
    let zebra = seed_item(&path, MediaKind::Movie, "Zebra", Some(2001)).unwrap();
    let apple = seed_item(&path, MediaKind::Book, "apple", Some(1999)).unwrap();
    let mango = seed_item(&path, MediaKind::Game, "Mango", None).unwrap();
    add_membership(&path, &seeded[0].id, &zebra.id).unwrap();
    add_membership(&path, &seeded[0].id, &apple.id).unwrap();
    add_membership(&path, &seeded[0].id, &mango.id).unwrap();

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("sort-title", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let apple_top = window
            .find(format!("item-row-{}", apple.id))
            .bounds()
            .origin
            .y;
        let mango_top = window
            .find(format!("item-row-{}", mango.id))
            .bounds()
            .origin
            .y;
        let zebra_top = window
            .find(format!("item-row-{}", zebra.id))
            .bounds()
            .origin
            .y;
        assert!(apple_top < mango_top);
        assert!(mango_top < zebra_top);
        assert!(window.try_find(format!("move-up-{}", zebra.id)).is_none());
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("sort-year", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let apple_top = window
            .find(format!("item-row-{}", apple.id))
            .bounds()
            .origin
            .y;
        let mango_top = window
            .find(format!("item-row-{}", mango.id))
            .bounds()
            .origin
            .y;
        let zebra_top = window
            .find(format!("item-row-{}", zebra.id))
            .bounds()
            .origin
            .y;
        assert!(apple_top < zebra_top);
        assert!(zebra_top < mango_top);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("sort-manual", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let apple_top = window
            .find(format!("item-row-{}", apple.id))
            .bounds()
            .origin
            .y;
        let mango_top = window
            .find(format!("item-row-{}", mango.id))
            .bounds()
            .origin
            .y;
        let zebra_top = window
            .find(format!("item-row-{}", zebra.id))
            .bounds()
            .origin
            .y;
        assert!(zebra_top < apple_top);
        assert!(apple_top < mango_top);
        assert!(window.find(format!("move-up-{}", apple.id)).visible());
    })
    .unwrap();

    let stored: Vec<String> = list_items::all(&Database::open(&path).unwrap(), &seeded[0].id)
        .unwrap()
        .into_iter()
        .map(|item| item.title)
        .collect();
    assert_eq!(stored, ["Zebra", "apple", "Mango"]);
}

#[gpui_kit::test]
fn selecting_another_list_resets_the_sort_to_manual(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["First", "Second"]).unwrap();
    let zebra = seed_item(&path, MediaKind::Movie, "Zebra", None).unwrap();
    let apple = seed_item(&path, MediaKind::Book, "apple", None).unwrap();

    for list in &seeded {
        add_membership(&path, &list.id, &zebra.id).unwrap();
        add_membership(&path, &list.id, &apple.id).unwrap();
    }

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("sort-title", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", seeded[1].id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let apple_top = window
            .find(format!("item-row-{}", apple.id))
            .bounds()
            .origin
            .y;
        let zebra_top = window
            .find(format!("item-row-{}", zebra.id))
            .bounds()
            .origin
            .y;
        assert!(zebra_top < apple_top);
    })
    .unwrap();
}

#[gpui_kit::test]
fn renaming_a_tag_updates_its_chip(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let tag = seed_tag(&path, "Sci-Fi").unwrap();
    {
        let database = Database::open(&path).unwrap();
        tags::attach_to_item(&database, &item.id, &tag.id).unwrap();
    }

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-tags-{}", item.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("rename-tag-{}", tag.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("tag-rename-input").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "Science Fiction");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-tag-rename", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        let chip = window.find(format!("item-tag-{}-{}", item.id, tag.id));
        assert!(chip.visible());
        assert_eq!(chip.label(), Some("Science Fiction"));
    })
    .unwrap();

    let stored = tags::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].id, tag.id);
    assert_eq!(stored[0].name, "Science Fiction");
}

#[gpui_kit::test]
fn deleting_a_tag_asks_for_confirmation(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let tag = seed_tag(&path, "Sci-Fi").unwrap();
    {
        let database = Database::open(&path).unwrap();
        tags::attach_to_item(&database, &item.id, &tag.id).unwrap();
    }

    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-tags-{}", item.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("delete-tag-{}", tag.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("tag-delete-confirmation").visible());
        assert!(window.try_find(format!("tag-toggle-{}", tag.id)).is_none());
        window.click("cancel-tag-delete", cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("tag-delete-confirmation").is_none());
        window.click(format!("delete-tag-{}", tag.id), cx);
    })
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("confirm-tag-delete", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        assert!(window.try_find(format!("tag-toggle-{}", tag.id)).is_none());
        assert!(
            window
                .try_find(format!("item-tag-{}-{}", item.id, tag.id))
                .is_none()
        );
    })
    .unwrap();

    let database = Database::open(&path).unwrap();
    assert!(tags::all(&database).unwrap().is_empty());
    assert!(tags::for_item(&database, &item.id).unwrap().is_empty());
}

#[gpui_kit::test]
fn pressing_enter_saves_the_list_name(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-list", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "Queue");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("list-editor").is_none());
        assert!(window.find_by_label("Queue").visible());
    })
    .unwrap();
    let names: Vec<String> = lists::all(&Database::open(&path).unwrap())
        .unwrap()
        .into_iter()
        .map(|list| list.name)
        .collect();
    assert_eq!(names, ["Queue"]);
}

#[gpui_kit::test]
fn pressing_enter_in_the_search_box_searches(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let search: MetadataSearch = Arc::new(|kind: MediaKind, query: &str| {
        if kind == MediaKind::Show && query == "dark" {
            Ok(vec![found_show()])
        } else {
            Ok(Vec::new())
        }
    });
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        ready(&temporary),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("item-kind-show", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dark");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
        assert_eq!(
            window.find("search-result-tvmaze-42").label(),
            Some("Dark (2017)")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn all_items_returns_from_a_list_or_the_about_screen(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_lists(&path, &["Queue"]).unwrap();
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let all_items = window.find("all-items");
        assert_eq!(all_items.label(), Some("All items"));
        window.click(format!("list-row-{}", seeded[0].id), cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("list-panel").visible());
        window.click("all-items", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("list-panel").is_none());
        assert!(window.find(format!("item-row-{}", item.id)).visible());
        window.click("about-button", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("about-screen").visible());
        window.click("all-items", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-screen").is_none());
        assert!(window.find(format!("item-row-{}", item.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn all_items_is_reachable_in_the_rail(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(960.0), px(600.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let all_items = window.find("all-items");
        assert!(all_items.visible());
        assert_eq!(all_items.label(), Some("All items"));
        assert_eq!(all_items.bounds().size, size(px(32.0), px(32.0)));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_failed_first_load_is_not_an_empty_library_and_can_be_retried(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    std::fs::create_dir_all(&path).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("lists-error").role(), Some(Role::Alert));
        assert!(window.try_find("empty-state").is_none());
        assert!(window.try_find("add-item").is_none());
        window.click("settings-button", cx);
        window.render_frame(cx);
        assert!(window.find("settings-screen").visible());
        window.click("all-items", cx);
    })
    .unwrap();

    std::fs::remove_dir(&path).unwrap();
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    click(cx, handle, "retry-load").unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("lists-error").is_none());
        assert!(window.find(format!("item-row-{}", item.id)).visible());
    })
    .unwrap();
}

fn break_database(path: &Path) -> CoreResult<()> {
    std::fs::remove_file(path)?;
    std::fs::create_dir_all(path)?;

    Ok(())
}

#[gpui_kit::test]
fn a_failed_save_keeps_the_library_and_what_was_typed(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_library(cx, &path).unwrap();
    break_database(&path).unwrap();

    click(cx, handle, "add-item").unwrap();
    click(cx, handle, "item-title-input").unwrap();
    cx.simulate_input(handle, "A long title");
    click(cx, handle, "save-item").unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("lists-error").role(), Some(Role::Alert));
        assert!(window.find("item-editor").visible());
        assert_eq!(window.find("item-title-input").focused(), Some(true));
    })
    .unwrap();

    std::fs::remove_dir(&path).unwrap();
    click(cx, handle, "save-item").unwrap();
    assert_eq!(stored_titles(&path).unwrap(), ["A long title"]);
    assert_ne!(item.title, "A long title");
}

#[gpui_kit::test]
fn a_failed_edit_from_a_pick_keeps_what_was_typed(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_pick(cx, &path).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("pick-card-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-edit-{}", item.id), cx);
        window.render_frame(cx);
    })
    .unwrap();
    break_database(&path).unwrap();
    click(cx, handle, "save-item").unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("lists-error").visible());
        assert!(window.find("item-editor").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn shortcuts_work_after_the_focused_panel_is_gone(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", None).unwrap();
    let season = seed_season(&path, &show.id, 1).unwrap();
    let handle = open_library(cx, &path).unwrap();
    let row = format!("item-row-{}", show.id);

    cx.update_window(handle, |_, window, cx| {
        let finds = |window: &mut Window, cx: &mut gpui_kit::App| {
            window.render_frame(cx);
            window.press("ctrl-f", cx);
            window.render_frame(cx);
            assert_eq!(window.find("library-search").focused(), Some(true));
            window.press("escape", cx);
            window.render_frame(cx);
        };
        window.render_frame(cx);
        tab_to(window, cx, &row);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-panel").focused(), Some(true));
        window.click("all-items", cx);
        finds(window, cx);

        window.click(row.clone(), cx);
        window.render_frame(cx);
        window.click(format!("season-delete-{}", season.id), cx);
        window.render_frame(cx);
        window.click(format!("item-lists-{}", show.id), cx);
        finds(window, cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn closing_the_details_beside_a_form_leaves_the_form_focused(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-edit-{}", item.id), cx);
        window.render_frame(cx);
        window.click("detail-close", cx);
        window.render_frame(cx);
        assert_eq!(window.find("item-title-input").focused(), Some(true));
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("item-editor").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_failed_change_shows_a_banner_that_can_be_dismissed(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_library(cx, &path).unwrap();
    break_database(&path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-status-{}-movie-done", item.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("lists-error").visible());
        assert!(window.find("page-header").visible());
        assert!(window.find(format!("item-row-{}", item.id)).visible());
        window.click("dismiss-error", cx);
        window.render_frame(cx);
        assert!(window.try_find("lists-error").is_none());
        assert!(window.find(format!("item-row-{}", item.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn add_item_appears_only_in_the_library(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(1280.0), px(800.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("add-item").visible());
        window.click("about-button", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("about-screen").visible());
        assert!(window.try_find("add-item").is_none());
        window.click("settings-button", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("settings-screen").visible());
        assert!(window.try_find("add-item").is_none());
        window.click("all-items", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("add-item").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn content_starts_at_the_top_left_of_the_main_area(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let items = window.find("items").bounds();
        let title = window.find("page-title").bounds();
        let header = window.find("page-header").bounds();

        assert_eq!(items.origin.x, title.origin.x);
        assert!(items.origin.y - (header.origin.y + header.size.height) <= px(24.0));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_long_library_scrolls_instead_of_overflowing(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    for number in 0..30 {
        seed_item(&path, MediaKind::Book, &format!("Book {number}"), None).unwrap();
    }
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let viewport = window.find("main-scroll").bounds();

        assert!(viewport.origin.y + viewport.size.height <= px(800.0));
        assert!(window.find("items").bounds().size.height > viewport.size.height);
    })
    .unwrap();
}

fn seed_status(path: &Path, item_id: &str, status_id: &str) -> CoreResult<()> {
    let database = Database::open(path)?;
    items::set_status(&database, item_id, status_id)?;

    Ok(())
}

#[gpui_kit::test]
fn shelves_show_their_items_and_counts(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let active = seed_item(&path, MediaKind::Show, "Dark", Some(2017)).unwrap();
    let done = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let planned = seed_item(&path, MediaKind::Book, "Piranesi", Some(2020)).unwrap();
    seed_status(&path, &active.id, "show-active").unwrap();
    seed_status(&path, &done.id, "movie-done").unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("page-title").label(), Some("All items"));
        assert_eq!(window.find("page-count").label(), Some("3"));
        window.click("shelf-up-next", cx);
        window.render_frame(cx);

        assert_eq!(window.find("page-title").label(), Some("Up next"));
        assert_eq!(window.find("page-count").label(), Some("1"));
        assert!(window.find(format!("item-row-{}", active.id)).visible());
        assert!(
            window
                .try_find(format!("item-row-{}", planned.id))
                .is_none()
        );

        window.click("shelf-finished", cx);
        window.render_frame(cx);
        assert_eq!(window.find("page-title").label(), Some("Finished"));
        assert!(window.find(format!("item-row-{}", done.id)).visible());
        assert!(window.try_find(format!("item-row-{}", active.id)).is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_empty_shelf_says_what_it_holds(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Book, "Piranesi", None).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("shelf-finished", cx);
        window.render_frame(cx);

        let empty = window.find("empty-state");
        assert_eq!(empty.label(), Some("Nothing finished yet"));
        assert_eq!(empty.role(), Some(Role::Status));
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_kind_filter_narrows_the_library(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let movie = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let book = seed_item(&path, MediaKind::Book, "Piranesi", Some(2020)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("filter-book", cx);
        window.render_frame(cx);

        assert_eq!(window.find("page-count").label(), Some("1"));
        assert!(window.find(format!("item-row-{}", book.id)).visible());
        assert!(window.try_find(format!("item-row-{}", movie.id)).is_none());

        window.click("filter-all", cx);
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", movie.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn up_next_tiles_lead_the_library_and_open_details(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let active = seed_item(&path, MediaKind::Game, "Outer Wilds", Some(2019)).unwrap();
    let planned = seed_item(&path, MediaKind::Book, "Piranesi", Some(2020)).unwrap();
    seed_status(&path, &active.id, "game-active").unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let shelf = window.find("up-next").bounds();
        let items = window.find("items").bounds();

        assert!(shelf.origin.y < items.origin.y);
        assert!(window.find(format!("up-next-{}", active.id)).visible());
        assert!(window.try_find(format!("up-next-{}", planned.id)).is_none());

        window.click(format!("up-next-{}", active.id), cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Outer Wilds"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_list_title_and_count_head_the_page(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let list = seed_lists(&path, &["Winter reading"]).unwrap().remove(0);
    let book = seed_item(&path, MediaKind::Book, "Piranesi", None).unwrap();
    add_membership(&path, &list.id, &book.id).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", list.id), cx);
        window.render_frame(cx);

        let title = window.find("page-title");
        assert_eq!(title.label(), Some("Winter reading"));
        assert_eq!(title.role(), Some(Role::Heading));
        assert_eq!(window.find("page-count").label(), Some("1"));
        assert!(window.find("rename-list").visible());
        assert!(window.find("add-item").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_detail_panel_docks_beside_the_list_on_a_wide_window(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);

        let panel = window.find("detail-panel").bounds();
        let main = window.find("main-scroll").bounds();
        assert_eq!(panel.size.width, px(360.0));
        assert_eq!(panel.origin.x + panel.size.width, px(1280.0));
        assert!(main.origin.x + main.size.width <= panel.origin.x);
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_detail_panel_is_a_drawer_over_the_list_below_1280(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1100.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let main_before = window.find("main-scroll").bounds();
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);

        let main_after = window.find("main-scroll").bounds();
        assert_eq!(main_after.size.width, main_before.size.width);
        assert!(window.find("detail-panel").visible());
        assert!(window.find("detail-close").visible());
    })
    .unwrap();
}

fn open_drawer_over(
    cx: &mut TestAppContext,
    path: PathBuf,
    item_id: &str,
) -> Result<AnyWindowHandle> {
    let handle = open_shell(
        cx,
        size(px(1100.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )?;
    cx.run_until_parked();
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{item_id}"), cx);
        window.render_frame(cx);
    })?;

    Ok(handle)
}

#[gpui_kit::test]
fn clicks_in_the_drawer_never_reach_the_rows_below(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let ids: Vec<String> = (0..12)
        .map(|number| {
            let title = format!("Movie {number}");
            seed_item(&path, MediaKind::Movie, &title, None).unwrap().id
        })
        .collect();
    let handle = open_drawer_over(cx, path.clone(), &ids[0]).unwrap();

    cx.update_window(handle, |_, window, cx| {
        let low = gpui_kit::point(px(12.0), px(700.0));
        window.click_at("detail-panel", low, cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Movie 0"));

        window.click(format!("item-status-{}-movie-done", ids[0]), cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Movie 0"));
    })
    .unwrap();
    cx.run_until_parked();

    let database = Database::open(&path).unwrap();
    let changed = items::get(&database, &ids[0]).unwrap().unwrap();
    assert_eq!(changed.status_id, "movie-done");
}

#[gpui_kit::test]
fn closing_the_drawer_does_not_press_add_item(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_drawer_over(cx, path, &item.id).unwrap();

    cx.update_window(handle, |_, window, cx| {
        let over_add_item = gpui_kit::point(px(6.0), px(26.0));
        window.click_at("detail-close", over_add_item, cx);
        window.render_frame(cx);

        assert!(window.try_find("detail-panel").is_none());
        assert!(window.try_find("item-editor").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn clicking_a_row_selects_it_for_the_detail_panel(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let first = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let second = seed_item(&path, MediaKind::Book, "Piranesi", Some(2020)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", first.id), cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Dune"));

        window.click(format!("item-row-{}", second.id), cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Piranesi"));
        assert!(window.find(format!("item-delete-{}", second.id)).visible());
        assert!(
            window
                .try_find(format!("item-delete-{}", first.id))
                .is_none()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn saving_keys_puts_them_in_the_key_store_and_not_in_a_file(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let secrets = Arc::new(keys::MemoryStore::default());
    let handle =
        open_shell_with_secrets(cx, StorageState::Ready(path.clone()), secrets.clone()).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-button", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        scroll_down(window, cx, "page-scroll");
        window.click("tmdb-key-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "my-token");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("igdb-client-id-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "client-id");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("igdb-client-secret-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "client-secret");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("save-keys", cx);
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(
        label_of(cx, handle, "keys-message").as_deref(),
        Some("Keys saved")
    );
    let keys = keys::ApiKeys::load(secrets.as_ref()).unwrap();
    assert_eq!(keys.tmdb_token.as_deref(), Some("my-token"));
    assert_eq!(keys.igdb_client_id.as_deref(), Some("client-id"));
    assert_eq!(keys.igdb_client_secret.as_deref(), Some("client-secret"));
    assert!(!temporary.path().join(keys::FILE_NAME).exists());

    let database = Database::open(&path).unwrap();
    assert_eq!(settings::get(&database, "tmdb_token").unwrap(), None);
}

#[gpui_kit::test]
fn removing_keys_clears_the_key_store(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let secrets = Arc::new(keys::MemoryStore::default());
    keys::ApiKeys {
        tmdb_token: Some("secret".to_owned()),
        igdb_client_id: Some("id".to_owned()),
        igdb_client_secret: Some("secret".to_owned()),
    }
    .save(secrets.as_ref())
    .unwrap();

    let handle = open_shell_with_secrets(cx, StorageState::Ready(path), secrets.clone()).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-button", cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        scroll_down(window, cx, "page-scroll");
        assert!(window.find("remove-keys").visible());
        window.click("remove-keys", cx);
        window.render_frame(cx);
        assert_eq!(window.find("cancel-remove-keys").focused(), Some(true));
    })
    .unwrap();
    cx.run_until_parked();
    assert_ne!(
        keys::ApiKeys::load(secrets.as_ref()).unwrap(),
        keys::ApiKeys::default()
    );

    click(cx, handle, "confirm-remove-keys").unwrap();
    assert_eq!(
        label_of(cx, handle, "keys-message").as_deref(),
        Some("Keys removed")
    );

    let keys = keys::ApiKeys::load(secrets.as_ref()).unwrap();
    assert_eq!(keys, keys::ApiKeys::default());
}

#[gpui_kit::test]
fn escape_closes_the_detail_panel_and_enter_reopens_it(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        assert!(window.find("detail-panel").visible());
        assert_eq!(
            window.find(format!("item-row-{}", item.id)).focused(),
            Some(true)
        );

        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("detail-panel").is_none());

        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Dune"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn escape_closes_an_inline_panel_before_the_detail_panel(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-tags-{}", item.id), cx);
        window.render_frame(cx);
        assert!(window.find("tag-picker").visible());

        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("tag-picker").is_none());
        assert!(window.find("detail-panel").visible());

        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("detail-panel").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn escape_cancels_the_item_editor_while_typing(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(1280.0), px(800.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
        assert_eq!(window.find("metadata-search-input").focused(), Some(true));
    })
    .unwrap();
    cx.simulate_input(handle, "Dune");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("item-editor").is_none());
        assert!(window.find("empty-state").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn escape_cancels_a_delete_confirmation(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-delete-{}", item.id), cx);
        window.render_frame(cx);
        assert!(window.find("item-delete-confirmation").visible());

        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("item-delete-confirmation").is_none());
        assert!(window.find(format!("item-row-{}", item.id)).visible());
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(
        items::all(&Database::open(&path).unwrap()).unwrap().len(),
        1
    );
}

#[gpui_kit::test]
fn tab_reaches_an_item_row_and_enter_opens_it(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Book, "Piranesi", Some(2020)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let row = format!("item-row-{}", item.id);
        let mut presses = 0;
        while window.find(row.clone()).focused() != Some(true) && presses < 40 {
            window.press("tab", cx);
            presses += 1;
        }

        assert_eq!(window.find(row.clone()).focused(), Some(true));
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Piranesi"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn about_credits_every_source_and_explains_privacy(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(1280.0), px(800.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("about-button", cx);
        window.render_frame(cx);

        for credit in [
            "about-tvmaze",
            "about-tmdb",
            "about-openlibrary",
            "about-igdb",
        ] {
            assert!(window.find(credit).visible(), "{credit} is missing");
        }
        let privacy = window.find("about-privacy");
        assert!(privacy.visible());
        assert_eq!(privacy.role(), Some(Role::Region));
        assert_eq!(privacy.label(), Some("Privacy"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn about_offers_an_optional_ko_fi_link(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(1280.0), px(800.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("about-button", cx);
        window.render_frame(cx);

        scroll_down(window, cx, "page-scroll");
        let support = window.find("about-support");
        assert!(support.visible());
        assert_eq!(support.role(), Some(Role::Region));
        assert_eq!(support.label(), Some("Support"));
        let link = window.find("kofi-link");
        assert!(link.visible());
        assert_eq!(link.label(), Some("Support Loregalia on Ko-fi"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_grid_layout_shows_tiles_and_is_remembered(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.clone()),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", item.id)).visible());
        window.click("layout-grid", cx);
        window.render_frame(cx);

        assert!(window.try_find(format!("item-row-{}", item.id)).is_none());
        let tile = window.find(format!("item-tile-{}", item.id));
        assert_eq!(tile.label(), Some("Dune"));
        window.click(format!("item-tile-{}", item.id), cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Dune"));
    })
    .unwrap();
    cx.run_until_parked();

    let database = Database::open(&path).unwrap();
    assert_eq!(settings::layout(&database).unwrap(), settings::Layout::Grid);

    let reopened = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();
    cx.update_window(reopened, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("item-tile-{}", item.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_grid_tile_opens_from_the_keyboard(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    settings::set_layout(&Database::open(&path).unwrap(), settings::Layout::Grid).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let tile = format!("item-tile-{}", item.id);
        for _ in 0..40 {
            if window.find(tile.clone()).focused() == Some(true) {
                break;
            }
            window.press("tab", cx);
            window.render_frame(cx);
        }
        assert_eq!(window.find(tile).focused(), Some(true));
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Dune"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn grid_tiles_fit_beside_the_docked_detail_panel(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    for number in 0..8 {
        seed_item(&path, MediaKind::Book, &format!("Book {number}"), None).unwrap();
    }
    let item = items::all(&Database::open(&path).unwrap())
        .unwrap()
        .remove(0);
    settings::set_layout(&Database::open(&path).unwrap(), settings::Layout::Grid).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-tile-{}", item.id), cx);
        window.render_frame(cx);
        let panel = window.find("detail-panel").bounds();
        let grid = window.find("items").bounds();
        let tile = window.find(format!("item-tile-{}", item.id)).bounds();

        assert!(grid.origin.x + grid.size.width <= panel.origin.x);
        assert!(tile.size.width >= px(144.0));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_new_item_form_replaces_the_page_and_starts_with_the_search(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let search: MetadataSearch = Arc::new(|_, _| Ok(vec![found_show()]));
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        ready(&temporary),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
        window.render_frame(cx);

        assert!(window.try_find("page-header").is_none());
        assert_eq!(window.find("metadata-search-input").focused(), Some(true));
        let search = window.find("metadata-search-input").bounds();
        let title = window.find("item-title-input").bounds();
        assert!(search.origin.y < title.origin.y);
        window.click("item-kind-show", cx);
        window.render_frame(cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dark");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("search-cover-tvmaze-42").visible());
        window.click("search-result-tvmaze-42", cx);
        window.render_frame(cx);
        assert!(window.find("search-chosen-tvmaze-42").visible());
        assert_ne!(window.find("save-item").disabled(), Some(true));
        window.click("cancel-item", cx);
        window.render_frame(cx);
        assert!(window.find("page-header").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_empty_library_offers_to_add_the_first_item(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let handle = open_shell(cx, size(px(1280.0), px(800.0)), ready(&temporary), None).unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("empty-add-item", cx);
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_empty_filter_names_the_kind_instead_of_claiming_an_empty_library(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Book, "Piranesi", None).unwrap();
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("filter-game", cx);
        window.render_frame(cx);
        assert_eq!(window.find("empty-state").label(), Some("No games here"));
    })
    .unwrap();
}

fn open_library(cx: &mut TestAppContext, path: &Path) -> Result<AnyWindowHandle> {
    let handle = open_shell(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.to_path_buf()),
        None,
    )?;
    cx.run_until_parked();
    Ok(handle)
}

fn tag_item(path: &Path, item_id: &str, tag_id: &str) -> CoreResult<()> {
    tags::attach_to_item(&Database::open(path)?, item_id, tag_id)?;
    Ok(())
}

#[gpui_kit::test]
fn ctrl_f_searches_the_library_and_escape_clears_it(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let dune = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let pokemon = seed_item(&path, MediaKind::Game, "Pokémon Rojo", Some(1996)).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("ctrl-f", cx);
        window.render_frame(cx);
        assert_eq!(window.find("library-search").focused(), Some(true));
    })
    .unwrap();
    cx.simulate_input(handle, "pokemon");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", pokemon.id)).visible());
        assert!(window.try_find(format!("item-row-{}", dune.id)).is_none());
        assert_eq!(window.find("page-count").label(), Some("1"));

        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", dune.id)).visible());
        assert_eq!(window.find("page-count").label(), Some("2"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn escape_in_the_search_clears_it_before_closing_the_details(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let dune = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", dune.id), cx);
        window.render_frame(cx);
        window.press("ctrl-f", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_input(handle, "zzz");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("no-matches").visible());
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.find("detail-panel").visible());
        assert!(window.find(format!("item-row-{}", dune.id)).visible());
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("detail-panel").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_search_without_matches_is_not_an_empty_library_and_can_be_cleared(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let dune = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("library-search", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "zzz");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("no-matches").label(), Some("No matches"));
        assert!(window.try_find("empty-state").is_none());
        window.click("clear-filters", cx);
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", dune.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn leaving_the_page_clears_the_search(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let dune = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("library-search", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "zzz");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("shelf-finished", cx);
        window.render_frame(cx);
        window.click("all-items", cx);
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", dune.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_library_sorts_by_title_and_year(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let zodiac = seed_item(&path, MediaKind::Movie, "Zodiac", Some(2007)).unwrap();
    let alien = seed_item(&path, MediaKind::Movie, "Alien", Some(1979)).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let order = |window: &mut Window| {
            let top = |id: &str| window.find(format!("item-row-{id}")).bounds().origin.y;
            top(&alien.id) < top(&zodiac.id)
        };
        assert!(!order(window));
        window.click("open-filters", cx);
        window.render_frame(cx);
        assert!(window.find("filter-panel").visible());
        window.click("library-sort-title", cx);
        window.render_frame(cx);
        assert!(order(window));
        window.click("library-sort-newest", cx);
        window.render_frame(cx);
        assert!(!order(window));
        window.click("library-sort-oldest", cx);
        window.render_frame(cx);
        assert!(order(window));
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("filter-panel").is_none());
        assert!(order(window));
    })
    .unwrap();
}

#[gpui_kit::test]
fn tags_filter_the_library(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let cozy = seed_item(&path, MediaKind::Book, "Cozy book", None).unwrap();
    let other = seed_item(&path, MediaKind::Book, "Other book", None).unwrap();
    let tag = seed_tag(&path, "cozy").unwrap();
    tag_item(&path, &cozy.id, &tag.id).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("open-filters", cx);
        window.render_frame(cx);
        window.click(format!("filter-tag-{}", tag.id), cx);
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", cozy.id)).visible());
        assert!(window.try_find(format!("item-row-{}", other.id)).is_none());
        window.click(format!("filter-tag-{}", tag.id), cx);
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", other.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn deleting_a_tag_removes_it_from_the_filter(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let cozy = seed_item(&path, MediaKind::Book, "Cozy book", None).unwrap();
    let other = seed_item(&path, MediaKind::Book, "Other book", None).unwrap();
    let tag = seed_tag(&path, "cozy").unwrap();
    tag_item(&path, &cozy.id, &tag.id).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("open-filters", cx);
        window.render_frame(cx);
        window.click(format!("filter-tag-{}", tag.id), cx);
        window.render_frame(cx);
        window.click(format!("item-row-{}", cozy.id), cx);
        window.render_frame(cx);
        window.click(format!("item-tags-{}", cozy.id), cx);
        window.render_frame(cx);
        window.click(format!("delete-tag-{}", tag.id), cx);
        window.render_frame(cx);
        window.click("confirm-tag-delete", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", cozy.id)).visible());
        assert!(window.find(format!("item-row-{}", other.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_filtered_list_hides_the_move_buttons(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let list = seed_lists(&path, &["Queue"]).unwrap().remove(0);
    let alpha = seed_item(&path, MediaKind::Book, "Alpha", None).unwrap();
    let beta = seed_item(&path, MediaKind::Book, "Beta", None).unwrap();
    add_membership(&path, &list.id, &alpha.id).unwrap();
    add_membership(&path, &list.id, &beta.id).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", list.id), cx);
        window.render_frame(cx);
        assert!(window.find(format!("move-up-{}", beta.id)).visible());
        window.click("library-search", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "beta");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", beta.id)).visible());
        assert!(window.try_find(format!("item-row-{}", alpha.id)).is_none());
        assert!(window.try_find(format!("move-up-{}", beta.id)).is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_add_picker_can_be_searched_and_stays_open(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let list = seed_lists(&path, &["Queue"]).unwrap().remove(0);
    let dune = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let dune_two = seed_item(&path, MediaKind::Movie, "Dune: Part Two", None).unwrap();
    let alien = seed_item(&path, MediaKind::Movie, "Alien", None).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", list.id), cx);
        window.render_frame(cx);
        window.click("add-existing-item", cx);
        window.render_frame(cx);
        assert_eq!(window.find("add-picker-input").focused(), Some(true));
    })
    .unwrap();
    cx.simulate_input(handle, "dune");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find(format!("add-to-list-{}", alien.id))
                .is_none()
        );
        window.click(format!("add-to-list-{}", dune.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", dune.id)).visible());
        assert!(
            window
                .find(format!("add-to-list-{}", dune_two.id))
                .visible()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_item_joins_and_leaves_lists_from_its_details(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let list = seed_lists(&path, &["Queue"]).unwrap().remove(0);
    let dune = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", dune.id), cx);
        window.render_frame(cx);
        window.click(format!("item-lists-{}", dune.id), cx);
        window.render_frame(cx);
        window.click(format!("list-toggle-{}", list.id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = || list_items::all(&Database::open(&path).unwrap(), &list.id).unwrap();
    assert_eq!(stored().len(), 1);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find(format!("detail-list-{}-{}", dune.id, list.id))
                .visible()
        );
        window.click(format!("list-toggle-{}", list.id), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(stored().is_empty());
}

#[gpui_kit::test]
fn the_list_picker_says_when_there_are_no_lists(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let dune = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", dune.id), cx);
        window.render_frame(cx);
        window.click(format!("item-lists-{}", dune.id), cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("list-picker-empty").label(),
            Some("Create a list in the sidebar first")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_finished_item_shows_when_it_was_finished(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let done = seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let planned = seed_item(&path, MediaKind::Movie, "Alien", Some(1979)).unwrap();
    seed_status(&path, &done.id, "movie-done").unwrap();
    let stored = items::get(&Database::open(&path).unwrap(), &done.id)
        .unwrap()
        .unwrap();
    let date = loregalia_core::dates::short(&stored.finished_on.unwrap()).unwrap();
    let expected = format!("Finished {date}");
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(format!("item-finished-{}", done.id)).label(),
            Some(expected.as_str())
        );
        assert!(
            window
                .try_find(format!("item-finished-{}", planned.id))
                .is_none()
        );
        window.click(format!("item-row-{}", done.id), cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("detail-finished").label(),
            Some(expected.as_str())
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_header_controls_stay_inside_the_page_at_every_layout(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let list = seed_lists(&path, &["A list with a rather long name to truncate"])
        .unwrap()
        .remove(0);
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    add_membership(&path, &list.id, &item.id).unwrap();

    for width in [960.0, 1024.0, 1280.0] {
        let handle = open_shell(
            cx,
            size(px(width), px(700.0)),
            StorageState::Ready(path.clone()),
            None,
        )
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(format!("item-row-{}", item.id), cx);
            window.render_frame(cx);
            for page in [None, Some(list.id.clone())] {
                if let Some(id) = page {
                    if width >= 1024.0 {
                        window.click(format!("list-row-{id}"), cx);
                    } else {
                        window.click(format!("list-button-{id}"), cx);
                    }
                    window.render_frame(cx);
                    window.click(format!("item-row-{}", item.id), cx);
                    window.render_frame(cx);
                }
                let header = window.find("page-header").bounds();
                let right = header.origin.x + header.size.width;
                for control in ["library-search", "add-item", "open-filters", "layout-grid"] {
                    let bounds = window.find(control).bounds();
                    assert!(
                        bounds.origin.x + bounds.size.width <= right,
                        "{control} leaves the page at {width}"
                    );
                }
                let search = window.find("library-search").bounds();
                let title = window.find("page-title").bounds();
                assert!(title.origin.x + title.size.width <= search.origin.x);
            }
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn many_tags_leave_room_for_the_library_in_the_smallest_window(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Book, "Piranesi", None).unwrap();
    for number in 0..120 {
        seed_tag(&path, &format!("sample tag {number}")).unwrap();
    }
    let handle = open_shell(
        cx,
        size(px(960.0), px(600.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("open-filters", cx);
        window.render_frame(cx);
        assert!(window.find("filter-tags").bounds().size.height <= px(120.0));
        assert!(window.find("main-scroll").bounds().size.height >= px(200.0));
    })
    .unwrap();
}

fn seed_lookup(
    path: &Path,
    kind: MediaKind,
    title: &str,
    source: Source,
    external_id: &str,
) -> CoreResult<items::Item> {
    items::create_from_lookup(
        &Database::open(path)?,
        kind,
        title,
        Some(2020),
        &items::Lookup {
            source,
            external_id: external_id.to_owned(),
            title: title.to_owned(),
            release_year: Some(2020),
            cover_url: None,
        },
    )
}

fn detailed(source: Source, external_id: &str, title: &str) -> Candidate {
    Candidate {
        source,
        external_id: external_id.to_owned(),
        title: title.to_owned(),
        release_year: Some(2020),
        cover_url: None,
        details: Some(Details {
            synopsis: Some("A short synopsis.".to_owned()),
            minutes: Some(155),
            pages: None,
            genres: vec!["Drama".to_owned(), "Mystery".to_owned()],
            creators: vec!["Someone".to_owned()],
            release_date: Some("2020-05-01".to_owned()),
            ..Details::default()
        }),
        edition: None,
    }
}

type Calls = Arc<std::sync::Mutex<Vec<String>>>;

fn counted(
    calls: &Calls,
    answer: impl Fn(Source, &str) -> CoreResult<Candidate> + Send + Sync + 'static,
) -> MetadataDetails {
    let calls = calls.clone();
    Arc::new(move |source, id: String| {
        if let Ok(mut calls) = calls.lock() {
            calls.push(id.clone());
        }
        answer(source, &id)
    })
}

fn open_with_details(
    cx: &mut TestAppContext,
    path: &Path,
    details: MetadataDetails,
) -> Result<AnyWindowHandle> {
    let handle = open_shell_with_services(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path.to_path_buf()),
        Arc::new(|_, _| Ok(vec![found_show()])),
        details,
    )?;
    cx.run_until_parked();
    Ok(handle)
}

fn pass_time(cx: &mut TestAppContext, rounds: usize) {
    for _ in 0..rounds {
        cx.background_executor.advance_clock(REFRESH_PACE);
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn details_fill_in_and_show_in_the_panel(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_lookup(&path, MediaKind::Show, "Dark", Source::TvMaze, "42").unwrap();
    let calls = Calls::default();
    let details = counted(&calls, |source, id| Ok(detailed(source, id, "Dark")));
    let handle = open_with_details(cx, &path, details).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        let label = |id: &str| window.find(id.to_owned()).label().map(str::to_owned);

        assert_eq!(
            label("detail-synopsis").as_deref(),
            Some("A short synopsis.")
        );
        assert_eq!(
            label("detail-length").as_deref(),
            Some("2 h 35 min an episode")
        );
        assert_eq!(label("detail-creator").as_deref(), Some("Someone"));
        assert_eq!(label("detail-genres").as_deref(), Some("Drama, Mystery"));
        assert_eq!(label("detail-released").as_deref(), Some("1 May 2020"));
        assert_eq!(
            window.find(format!("detail-source-{}", show.id)).label(),
            Some("https://www.tvmaze.com/shows/42")
        );
        scroll_down(window, cx, "detail-scroll");
        assert!(window.find(format!("detail-license-{}", show.id)).visible());
    })
    .unwrap();

    let stored = items::get(&Database::open(&path).unwrap(), &show.id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.details().unwrap().minutes, Some(155));
    assert_eq!(stored.release_date.as_deref(), Some("2020-05-01"));
}

#[gpui_kit::test]
fn a_hand_typed_item_asks_no_source_and_shows_no_facts(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Home video", None).unwrap();
    let calls = Calls::default();
    let details = counted(&calls, |source, id| Ok(detailed(source, id, "x")));
    let handle = open_with_details(cx, &path, details).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        assert!(window.try_find("detail-facts").is_none());
        assert!(window.try_find("detail-synopsis").is_none());
        assert!(
            window
                .try_find(format!("detail-source-{}", item.id))
                .is_none()
        );
    })
    .unwrap();
    assert!(calls.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn existing_items_fill_in_one_at_a_time_newest_first(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    for id in ["1", "2", "3"] {
        seed_lookup(&path, MediaKind::Game, id, Source::Igdb, id).unwrap();
    }
    let calls = Calls::default();
    let details = counted(&calls, |source, id| Ok(detailed(source, id, id)));
    open_with_details(cx, &path, details).unwrap();

    assert_eq!(*calls.lock().unwrap(), ["3"]);
    pass_time(cx, 1);
    assert_eq!(*calls.lock().unwrap(), ["3", "2"]);
    pass_time(cx, 5);
    assert_eq!(*calls.lock().unwrap(), ["3", "2", "1"]);
}

#[gpui_kit::test]
fn scattered_failures_do_not_stop_the_others(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    for id in ["1", "2", "3", "4", "5", "6", "7", "8"] {
        seed_lookup(&path, MediaKind::Game, id, Source::Igdb, id).unwrap();
    }
    let calls = Calls::default();
    let details = counted(&calls, |source, id| {
        if ["2", "4", "6", "8"].contains(&id) {
            Err(Error::ConnectionFailed)
        } else {
            Ok(detailed(source, id, id))
        }
    });
    open_with_details(cx, &path, details).unwrap();
    pass_time(cx, 12);

    assert_eq!(
        *calls.lock().unwrap(),
        ["8", "7", "6", "5", "4", "3", "2", "1"]
    );
}

#[gpui_kit::test]
fn filling_in_stops_after_three_failures_in_a_row(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    for id in ["1", "2", "3", "4", "5"] {
        seed_lookup(&path, MediaKind::Game, id, Source::Igdb, id).unwrap();
    }
    let calls = Calls::default();
    let details = counted(&calls, |_, _| Err(Error::ConnectionFailed));
    open_with_details(cx, &path, details).unwrap();
    pass_time(cx, 8);

    assert_eq!(calls.lock().unwrap().len(), 3);
}

#[gpui_kit::test]
fn a_rate_limit_stops_filling_in_at_once(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    for id in ["1", "2", "3"] {
        seed_lookup(&path, MediaKind::Movie, id, Source::Tmdb, id).unwrap();
    }
    let calls = Calls::default();
    let details = counted(&calls, |_, _| Err(Error::RateLimited));
    open_with_details(cx, &path, details).unwrap();
    pass_time(cx, 8);

    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[gpui_kit::test]
fn an_item_the_source_lost_is_asked_for_only_once(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_lookup(&path, MediaKind::Show, "Gone", Source::TvMaze, "42").unwrap();
    let calls = Calls::default();
    let missing = || counted(&calls, |_, _| Err(Error::HttpStatus { code: 404 }));
    open_with_details(cx, &path, missing()).unwrap();
    open_with_details(cx, &path, missing()).unwrap();

    assert_eq!(calls.lock().unwrap().len(), 1);
    let stored = items::get(&Database::open(&path).unwrap(), &show.id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.title, "Gone");
}

#[gpui_kit::test]
fn adding_an_item_resumes_after_the_connection_returns(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    for id in ["1", "2", "3"] {
        seed_lookup(&path, MediaKind::Game, id, Source::Igdb, id).unwrap();
    }
    let online = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let answer = online.clone();
    let calls = Calls::default();
    let details = counted(&calls, move |source, id| {
        if answer.load(std::sync::atomic::Ordering::SeqCst) {
            Ok(detailed(source, id, id))
        } else {
            Err(Error::ConnectionFailed)
        }
    });
    let handle = open_with_details(cx, &path, details).unwrap();
    pass_time(cx, 6);
    assert_eq!(calls.lock().unwrap().len(), 3);
    online.store(true, std::sync::atomic::Ordering::SeqCst);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
        window.render_frame(cx);
        window.click("item-kind-show", cx);
        window.render_frame(cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "dark");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-result-tvmaze-42", cx);
        window.render_frame(cx);
        window.click("save-item", cx);
    })
    .unwrap();
    cx.run_until_parked();
    pass_time(cx, 6);

    let asked = calls.lock().unwrap()[3..].to_vec();
    assert_eq!(asked, ["42", "3", "2", "1"]);
}

#[gpui_kit::test]
fn a_long_synopsis_opens_and_closes(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let movie = seed_lookup(&path, MediaKind::Movie, "Dune", Source::Tmdb, "1").unwrap();
    let details = Arc::new(|source, id: String| {
        let mut candidate = detailed(source, &id, "Dune");
        if let Some(details) = &mut candidate.details {
            details.synopsis = Some("é ".repeat(200));
        }
        Ok(candidate)
    });
    let handle = open_with_details(cx, &path, details).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", movie.id), cx);
        window.render_frame(cx);
        let length = |window: &mut Window| {
            window
                .find("detail-synopsis")
                .label()
                .map_or(0, |text| text.chars().count())
        };
        assert!(length(window) <= 281);
        window.click("toggle-synopsis", cx);
        window.render_frame(cx);
        assert!(length(window) > 281);
        window.click("toggle-synopsis", cx);
        window.render_frame(cx);
        assert!(length(window) <= 281);
        assert!(
            window
                .try_find(format!("detail-license-{}", movie.id))
                .is_none()
        );
    })
    .unwrap();
}

fn open_with_seasons(
    cx: &mut TestAppContext,
    path: &Path,
    seasons: MetadataSeasons,
) -> Result<AnyWindowHandle> {
    let handle = open_window(
        cx,
        size(px(1280.0), px(800.0)),
        settings::Theme::Dark,
        None,
        |cx| {
            let mut shell = offline(Shell::new(
                StorageState::Ready(path.to_path_buf()),
                None,
                settings::Theme::Dark,
                memory_secrets(),
                cx,
            ));
            shell.use_seasons(seasons);
            shell
        },
    )?;
    cx.run_until_parked();
    Ok(handle)
}

#[gpui_kit::test]
fn seasons_come_from_tvmaze_without_touching_existing_ones(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_lookup(&path, MediaKind::Show, "Dark", Source::TvMaze, "42").unwrap();
    let first = seed_season(&path, &show.id, 1).unwrap();
    seasons::set_status(&Database::open(&path).unwrap(), &first.id, "show-done").unwrap();
    let handle = open_with_seasons(
        cx,
        &path,
        Arc::new(|id| {
            if id == "42" {
                Ok(vec![1, 2, 3])
            } else {
                Err(Error::HttpStatus { code: 404 })
            }
        }),
    )
    .unwrap();
    let fetch = format!("fetch-seasons-{}", show.id);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        window.click(fetch.clone(), cx);
    })
    .unwrap();
    cx.run_until_parked();
    let stored = seasons::all(&Database::open(&path).unwrap(), &show.id).unwrap();
    assert_eq!(stored.len(), 3);
    assert_eq!(stored[0].status_id, "show-done");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(fetch, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("seasons-fetch-message").label(),
            Some("TVmaze has no other seasons")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_failed_season_lookup_is_an_alert_and_adds_nothing(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_lookup(&path, MediaKind::Show, "Dark", Source::TvMaze, "42").unwrap();
    let by_hand = seed_item(&path, MediaKind::Show, "By hand", None).unwrap();
    let handle = open_with_seasons(cx, &path, Arc::new(|_| Err(Error::ConnectionFailed))).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        window.click(format!("fetch-seasons-{}", show.id), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let message = window.find("seasons-fetch-message");
        assert_eq!(message.role(), Some(Role::Alert));
        assert_eq!(
            message.label(),
            Some("Could not connect to TVmaze. Check your internet connection and try again.")
        );
        window.click(format!("item-row-{}", by_hand.id), cx);
        window.render_frame(cx);
        assert!(window.try_find("seasons-fetch-message").is_none());
        assert!(
            window
                .try_find(format!("fetch-seasons-{}", by_hand.id))
                .is_none()
        );
    })
    .unwrap();
    assert!(
        seasons::all(&Database::open(&path).unwrap(), &show.id)
            .unwrap()
            .is_empty()
    );
}

#[gpui_kit::test]
fn the_image_client_refuses_addresses_off_the_list(cx: &mut TestAppContext) {
    use gpui_kit::http_client::{Method, Request};
    use loregalia_app::http::ImageHttpClient;
    use std::sync::Mutex;

    let client = ImageHttpClient::new(cx.background_executor.clone());
    let request = Request::builder()
        .method(Method::GET)
        .uri("http://127.0.0.1:9/cover.png")
        .body(AsyncBody::default())
        .unwrap();
    let result = Arc::new(Mutex::new(None));
    let slot = result.clone();
    cx.background_executor
        .spawn(async move {
            *slot.lock().unwrap() = Some(client.send(request).await.map(|_| ()));
        })
        .detach();
    cx.run_until_parked();

    let error = result.lock().unwrap().take().unwrap().unwrap_err();
    assert!(error.to_string().contains("not on a metadata source"));
}

#[gpui_kit::test]
fn a_port_is_labelled_in_the_search_results(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let search: MetadataSearch = Arc::new(|_, _| {
        Ok(vec![
            found_game(),
            Candidate {
                external_id: "7".to_owned(),
                edition: Some("Port".to_owned()),
                ..found_game()
            },
        ])
    });
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        ready(&temporary),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("add-item", cx);
        window.render_frame(cx);
        window.click("item-kind-game", cx);
        window.render_frame(cx);
        window.click("metadata-search-input", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "outer wilds");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("search-result-igdb-7").label(),
            Some("Outer Wilds (2019, Port)")
        );
        assert_eq!(
            window
                .find(format!("search-result-igdb-{}", found_game().external_id))
                .label(),
            Some("Outer Wilds (2019)")
        );
    })
    .unwrap();
}

type CoverResult = Arc<std::sync::Mutex<Option<bool>>>;

fn fetch_cover(
    cx: &mut TestAppContext,
    answer: impl Fn(usize) -> CoreResult<Vec<u8>> + Send + Sync + 'static,
) -> (Arc<std::sync::atomic::AtomicUsize>, CoverResult) {
    use gpui_kit::http_client::{Method, Request};
    use loregalia_app::http::ImageHttpClient;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let tries = Arc::new(AtomicUsize::new(0));
    let counted = tries.clone();
    let client = ImageHttpClient::with_download(
        cx.background_executor.clone(),
        Arc::new(move |_| answer(counted.fetch_add(1, Ordering::SeqCst) + 1)),
    );
    let result = CoverResult::default();
    let slot = result.clone();
    let request = Request::builder()
        .method(Method::GET)
        .uri("https://images.igdb.com/cover.jpg")
        .body(AsyncBody::default());
    if let Ok(request) = request {
        cx.background_executor
            .spawn(async move {
                let succeeded = client.send(request).await.is_ok();
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(succeeded);
                }
            })
            .detach();
    }
    cx.run_until_parked();
    (tries, result)
}

#[gpui_kit::test]
fn a_cover_that_failed_is_tried_again_later(cx: &mut TestAppContext) {
    use loregalia_app::http::COVER_RETRIES;
    use std::sync::atomic::Ordering;

    let (tries, result) = fetch_cover(cx, |attempt| {
        if attempt < 3 {
            Err(Error::ConnectionFailed)
        } else {
            Ok(b"cover".to_vec())
        }
    });
    assert_eq!(tries.load(Ordering::SeqCst), 1);
    assert_eq!(*result.lock().unwrap(), None);

    cx.background_executor.advance_clock(COVER_RETRIES[0]);
    cx.run_until_parked();
    assert_eq!(tries.load(Ordering::SeqCst), 2);

    cx.background_executor.advance_clock(COVER_RETRIES[1]);
    cx.run_until_parked();
    assert_eq!(tries.load(Ordering::SeqCst), 3);
    assert_eq!(*result.lock().unwrap(), Some(true));
}

#[gpui_kit::test]
fn a_cover_that_keeps_failing_is_given_up(cx: &mut TestAppContext) {
    use loregalia_app::http::COVER_RETRIES;
    use std::sync::atomic::Ordering;

    let (tries, result) = fetch_cover(cx, |_| Err(Error::ConnectionFailed));
    for _ in 0..4 {
        cx.background_executor.advance_clock(COVER_RETRIES[1]);
        cx.run_until_parked();
    }
    assert_eq!(tries.load(Ordering::SeqCst), 3);
    assert_eq!(*result.lock().unwrap(), Some(false));
}

#[gpui_kit::test]
fn a_cover_that_does_not_exist_is_not_tried_again(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering;

    let (tries, result) = fetch_cover(cx, |_| Err(Error::HttpStatus { code: 404 }));
    assert_eq!(*result.lock().unwrap(), Some(false));
    assert_eq!(tries.load(Ordering::SeqCst), 1);
}

fn seed_many(path: &Path, count: usize) -> CoreResult<Vec<items::Item>> {
    let database = Database::open(path)?;
    (0..count)
        .map(|number| items::create(&database, MediaKind::Book, &format!("Book {number}"), None))
        .collect()
}

fn scroll_main(window: &mut Window, cx: &mut gpui_kit::App, y: f32) {
    window.scroll(
        "main-scroll",
        gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.0), px(y))),
        cx,
    );
    window.render_frame(cx);
    window.render_frame(cx);
}

#[gpui_kit::test]
fn a_large_list_draws_only_the_rows_near_the_window(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 400).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let drawn = |window: &Window| {
            seeded
                .iter()
                .filter(|item| window.try_find(format!("item-row-{}", item.id)).is_some())
                .count()
        };
        let first = format!("item-row-{}", seeded[0].id);
        let last = format!("item-row-{}", seeded[399].id);

        assert!(window.find(first.clone()).visible());
        assert!(window.try_find(last.clone()).is_none());
        assert!((9..40).contains(&drawn(window)), "{}", drawn(window));
        assert!(window.find("items").bounds().size.height >= px(400.0 * 85.0));

        scroll_main(window, cx, -1_000_000.0);
        assert!(window.find(last).visible());
        assert!(window.try_find(first).is_none());
        assert!((9..40).contains(&drawn(window)), "{}", drawn(window));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_large_grid_draws_only_the_tiles_near_the_window(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 400).unwrap();
    settings::set_layout(&Database::open(&path).unwrap(), settings::Layout::Grid).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let tile = |index: usize| format!("item-tile-{}", seeded[index].id);
        let drawn = seeded
            .iter()
            .filter(|item| window.try_find(format!("item-tile-{}", item.id)).is_some())
            .count();
        assert!(drawn < 60, "{drawn}");

        scroll_main(window, cx, -1_000_000.0);
        assert!(window.find(tile(399)).visible());
        assert!(window.try_find(tile(0)).is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn grid_columns_never_overlap_or_leave_the_page(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 12).unwrap();
    settings::set_layout(&Database::open(&path).unwrap(), settings::Layout::Grid).unwrap();

    for width in [960.0, 1024.0, 1280.0, 1440.0, 2000.0] {
        let handle = open_shell(
            cx,
            size(px(width), px(1400.0)),
            StorageState::Ready(path.clone()),
            None,
        )
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            for open in [false, true] {
                if open {
                    window.click(format!("item-tile-{}", seeded[0].id), cx);
                    window.render_frame(cx);
                }
                let bounds: Vec<_> = seeded
                    .iter()
                    .map(|item| window.find(format!("item-tile-{}", item.id)).bounds())
                    .collect();
                let page = window.find("main-scroll").bounds();
                for (index, tile) in bounds.iter().enumerate() {
                    assert!(tile.origin.x >= page.origin.x, "{width}");
                    assert!(
                        tile.origin.x + tile.size.width <= page.origin.x + page.size.width,
                        "{width}"
                    );
                    for other in &bounds[index + 1..] {
                        assert!(!tile.intersects(other), "{width} {open}");
                    }
                }
            }
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn changing_an_item_keeps_the_scroll_position(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 100).unwrap();
    let handle = open_library(cx, &path).unwrap();
    let row = format!("item-row-{}", seeded[50].id);

    let before = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            scroll_main(window, cx, -50.0 * 85.0);
            window.click(row.clone(), cx);
            window.render_frame(cx);
            let before = window.find(row.clone()).bounds().origin.y;
            window.click(format!("item-status-{}-book-active", seeded[50].id), cx);
            window.render_frame(cx);
            assert!(window.try_find("loading-state").is_none());
            before
        })
        .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(
            window
                .find(format!("item-status-{}", seeded[50].id))
                .label(),
            Some("In progress")
        );
        let after = window.find(row).bounds().origin.y;
        assert!((after - before).abs() < px(400.0), "{before:?} {after:?}");
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_form_returns_to_the_same_place_in_the_list(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 100).unwrap();
    let handle = open_library(cx, &path).unwrap();
    let row = format!("item-row-{}", seeded[50].id);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        scroll_main(window, cx, -50.0 * 85.0);
        window.click(row.clone(), cx);
        window.render_frame(cx);
        let before = window.find(row.clone()).bounds().origin.y;
        window.click(format!("item-edit-{}", seeded[50].id), cx);
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
        window.click("cancel-item", cx);
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(window.find(row).bounds().origin.y, before);
    })
    .unwrap();
}

#[gpui_kit::test]
fn another_shelf_search_or_sort_starts_at_the_top(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 100).unwrap();
    let handle = open_library(cx, &path).unwrap();
    let first = format!("item-row-{}", seeded[0].id);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("open-filters", cx);
        window.render_frame(cx);
        for action in ["filter-book", "library-sort-title", "all-items"] {
            scroll_main(window, cx, -4_000.0);
            assert!(window.try_find(first.clone()).is_none(), "{action}");
            window.click(action, cx);
            window.render_frame(cx);
            window.render_frame(cx);
            assert!(window.find(first.clone()).visible(), "{action}");
        }
    })
    .unwrap();
}

fn tab_to(window: &mut Window, cx: &mut gpui_kit::App, id: &str) -> usize {
    let id = id.to_owned();
    for presses in 0..120 {
        if window
            .try_find(id.clone())
            .is_some_and(|element| element.focused() == Some(true))
        {
            return presses;
        }
        window.press("tab", cx);
        window.render_frame(cx);
        window.render_frame(cx);
    }
    usize::MAX
}

#[gpui_kit::test]
fn arrow_keys_walk_a_long_list_and_bring_rows_into_view(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 100).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let first = format!("item-row-{}", seeded[0].id);
        assert!(tab_to(window, cx, &first) < 40);
        for _ in 0..30 {
            window.press("down", cx);
            window.render_frame(cx);
            window.render_frame(cx);
        }
        let row = window.find(format!("item-row-{}", seeded[30].id));
        assert_eq!(row.focused(), Some(true));
        let page = window.find("main-scroll").bounds();
        let bounds = row.bounds();
        assert!(bounds.origin.y >= page.origin.y);
        assert!(bounds.origin.y + bounds.size.height <= page.origin.y + page.size.height);

        window.press("end", cx);
        window.render_frame(cx);
        window.render_frame(cx);
        let last = window.find(format!("item-row-{}", seeded[99].id));
        assert_eq!(last.focused(), Some(true));
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Book 99"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_details_are_a_few_tabs_away_and_escape_returns_to_the_row(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 100).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let row = format!("item-row-{}", seeded[0].id);
        tab_to(window, cx, &row);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-panel").focused(), Some(true));

        let status = format!("item-status-{}-book-done", seeded[0].id);
        assert!(tab_to(window, cx, &status) <= 6);

        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("detail-panel").is_none());
        assert_eq!(window.find(row).focused(), Some(true));
    })
    .unwrap();
}

fn open_queue(
    cx: &mut TestAppContext,
    path: &Path,
    count: usize,
) -> Result<(AnyWindowHandle, String, Vec<items::Item>)> {
    let list = lists::create(&Database::open(path)?, "Queue")?;
    let seeded = seed_many(path, count)?;
    for item in &seeded {
        add_membership(path, &list.id, &item.id)?;
    }
    let handle = open_library(cx, path)?;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("list-row-{}", list.id), cx);
        window.render_frame(cx);
    })?;

    Ok((handle, list.id, seeded))
}

fn queue_order(path: &Path, list_id: &str) -> CoreResult<Vec<String>> {
    Ok(list_items::all(&Database::open(path)?, list_id)?
        .into_iter()
        .map(|item| item.title)
        .collect())
}

#[gpui_kit::test]
fn a_list_can_be_reordered_from_the_keyboard(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let (handle, list, seeded) = open_queue(cx, &path, 3).unwrap();

    cx.update_window(handle, |_, window, cx| {
        let button = format!("move-down-{}", seeded[0].id);
        assert!(tab_to(window, cx, &button) < 60);
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(window.try_find("detail-panel").is_none());
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(
        queue_order(&path, &list).unwrap(),
        ["Book 1", "Book 0", "Book 2"]
    );
}

#[gpui_kit::test]
fn clicking_move_up_twice_in_one_place_moves_the_same_item_twice(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let (handle, list, seeded) = open_queue(cx, &path, 4).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.click(format!("move-up-{}", seeded[3].id), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("move-up-{}", seeded[2].id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(
        queue_order(&path, &list).unwrap(),
        ["Book 0", "Book 3", "Book 1", "Book 2"]
    );
}

#[gpui_kit::test]
fn scrolling_between_two_clicks_moves_the_item_that_was_clicked(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let (handle, list, seeded) = open_queue(cx, &path, 40).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.click(format!("move-up-{}", seeded[3].id), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        scroll_main(window, cx, -85.0 * 5.0);
        window.click(format!("move-up-{}", seeded[7].id), cx);
    })
    .unwrap();
    cx.run_until_parked();

    let order = queue_order(&path, &list).unwrap();
    assert_eq!(order[2], "Book 3");
    assert_eq!(order[6], "Book 7");
}

#[gpui_kit::test]
fn an_item_moves_to_either_end_of_a_list_from_its_details(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let (handle, list, seeded) = open_queue(cx, &path, 3).unwrap();
    let id = seeded[2].id.clone();
    cx.update_window(handle, |_, window, cx| {
        window.click(format!("item-row-{id}"), cx);
        window.render_frame(cx);
        window.click(format!("move-to-top-{id}"), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        queue_order(&path, &list).unwrap(),
        ["Book 2", "Book 0", "Book 1"]
    );

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("move-to-bottom-{id}"), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        queue_order(&path, &list).unwrap(),
        ["Book 0", "Book 1", "Book 2"]
    );
}

#[gpui_kit::test]
fn opening_details_never_moves_the_rows_below_up_next(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 12).unwrap();
    for item in &seeded[..6] {
        seed_status(&path, &item.id, "book-active").unwrap();
    }
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let row = format!("item-row-{}", seeded[0].id);
        let before = window.find(row.clone()).bounds().origin.y;
        window.click(row.clone(), cx);
        window.render_frame(cx);
        window.render_frame(cx);

        assert_eq!(window.find(row).bounds().origin.y, before);
        window.click("up-next-all", cx);
        window.render_frame(cx);
        assert_eq!(window.find("page-title").label(), Some("Up next"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_up_next_tile_opens_from_the_keyboard(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Book, "Piranesi", None).unwrap();
    seed_status(&path, &item.id, "book-active").unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(tab_to(window, cx, "layout-grid") < 40);
        window.press("tab", cx);
        window.render_frame(cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Piranesi"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn links_are_links_and_open_from_the_keyboard(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let handle = open_library(cx, &path).unwrap();
    click(cx, handle, "about-button").unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("license-link").role(), Some(Role::Link));
        assert!(tab_to(window, cx, "license-link") < 40);
        window.press("enter", cx);
    })
    .unwrap();

    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/ManusolJ/loregalia/blob/main/LICENSE")
    );
}

#[gpui_kit::test]
fn another_item_opens_its_details_from_the_top(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", None).unwrap();
    for number in 1..=20 {
        seed_season(&path, &show.id, number).unwrap();
    }
    let movie = seed_item(&path, MediaKind::Show, "Severance", None).unwrap();
    for number in 1..=20 {
        seed_season(&path, &movie.id, number).unwrap();
    }
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        let top = window.find("detail-title").bounds().origin.y;
        window.scroll(
            "detail-scroll",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.0), px(-400.0))),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("detail-title").bounds().origin.y < top);

        window.click(format!("item-row-{}", movie.id), cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").bounds().origin.y, top);
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_season_that_exists_is_explained_beside_its_field(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", None).unwrap();
    let season = seed_season(&path, &show.id, 1).unwrap();
    seed_season(&path, &show.id, 2).unwrap();
    let handle = open_library(cx, &path).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        window.click(format!("item-seasons-{}", show.id), cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_input(handle, "1");
    cx.update_window(handle, |_, window, cx| window.press("enter", cx))
        .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("season-exists").label(),
            Some("Season 1 is already here")
        );
        assert!(window.try_find("lists-error").is_none());

        window.click(format!("season-delete-{}", season.id), cx);
        window.render_frame(cx);
        let row = window.find(format!("season-{}", season.id)).bounds();
        let question = window.find("season-delete-confirmation").bounds();
        assert!(row.contains(&question.center()));
        assert_eq!(window.find("cancel-season-delete").focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_taken_tag_name_is_explained_and_not_saved(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    seed_tag(&path, "Comfort").unwrap();
    let tag = seed_tag(&path, "Sci-Fi").unwrap();
    let handle = open_library(cx, &path).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-tags-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("rename-tag-{}", tag.id), cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_input(handle, "comfort");
    cx.update_window(handle, |_, window, cx| window.press("enter", cx))
        .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("tag-name-taken").role(), Some(Role::Alert));
        assert!(window.find("tag-rename-input").visible());
        assert!(window.try_find("lists-error").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn many_tags_stay_in_a_short_list_that_typing_narrows(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let tags: Vec<tags::Tag> = (10..40)
        .map(|number| seed_tag(&path, &format!("Tag {number}")).unwrap())
        .collect();
    let handle = open_library(cx, &path).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-tags-{}", item.id), cx);
        window.render_frame(cx);
        assert!(window.find("tag-list").bounds().size.height <= px(240.0));
        assert_eq!(window.find("tag-name-input").focused(), Some(true));
        assert!(window.find("tag-name-input").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "tag 25");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(format!("tag-toggle-{}", tags[15].id)).visible());
        assert!(
            window
                .try_find(format!("tag-toggle-{}", tags[0].id))
                .is_none()
        );
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let database = Database::open(&path).unwrap();
    assert_eq!(
        tags::for_item(&database, &item.id).unwrap(),
        [tags[15].clone()]
    );
    assert_eq!(tags::all(&database).unwrap().len(), 30);
}

#[gpui_kit::test]
fn shortcuts_work_after_the_focused_row_scrolls_away(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 200).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", seeded[0].id), cx);
        window.render_frame(cx);
        assert!(window.find("detail-panel").visible());
        scroll_main(window, cx, -9_000.0);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("detail-panel").is_none());
        window.press("ctrl-f", cx);
        window.render_frame(cx);
        assert_eq!(window.find("library-search").focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn many_tags_on_one_item_do_not_break_the_row_height(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 3).unwrap();
    for number in 0..40 {
        let tag = seed_tag(&path, &format!("a rather long tag {number}")).unwrap();
        tag_item(&path, &seeded[0].id, &tag.id).unwrap();
    }
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let row = |index: usize| {
            window
                .find(format!("item-row-{}", seeded[index].id))
                .bounds()
        };
        assert_eq!(row(0).size.height, row(1).size.height);
        assert!(!row(0).intersects(&row(1)));
    })
    .unwrap();
}

#[gpui_kit::test]
fn quick_changes_in_a_row_all_show(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 6).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for item in &seeded {
            window.click(format!("item-row-{}", item.id), cx);
            window.render_frame(cx);
            window.click(format!("item-status-{}-book-done", item.id), cx);
            window.render_frame(cx);
        }
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for item in &seeded {
            assert_eq!(
                window.find(format!("item-status-{}", item.id)).label(),
                Some("Read")
            );
        }
        assert!(window.try_find("lists-error").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn opening_details_keeps_the_clicked_tile_in_view(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded = seed_many(&path, 200).unwrap();
    settings::set_layout(&Database::open(&path).unwrap(), settings::Layout::Grid).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        scroll_main(window, cx, -3_000.0);
        let page = window.find("main-scroll").bounds();
        let inside = |window: &Window, tile: &str| {
            window.try_find(tile.to_owned()).is_some_and(|tile| {
                let bounds = tile.bounds();
                bounds.origin.y >= page.origin.y
                    && bounds.origin.y + bounds.size.height <= page.origin.y + page.size.height
            })
        };
        let tile = seeded
            .iter()
            .map(|item| format!("item-tile-{}", item.id))
            .rfind(|tile| inside(window, tile))
            .unwrap();

        window.click(tile.clone(), cx);
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(window.find("detail-panel").visible());
        assert!(inside(window, &tile));
    })
    .unwrap();
}

fn open_settings(cx: &mut TestAppContext, path: &Path) -> Result<AnyWindowHandle> {
    let handle = open_library(cx, path)?;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-button", cx);
        window.render_frame(cx);
    })?;
    Ok(handle)
}

fn export_message(cx: &mut TestAppContext, handle: AnyWindowHandle) -> Option<(Role, String)> {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let message = window.try_find("export-message")?;
        Some((message.role()?, message.label()?.to_owned()))
    })
    .ok()
    .flatten()
}

#[gpui_kit::test]
fn every_export_saves_where_the_user_chose(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_settings(cx, &path).unwrap();

    for (button, name) in [
        ("export-backup", "copy.db"),
        ("export-json", "copy.json"),
        ("export-csv", "copy.csv"),
    ] {
        let target = temporary.path().join(name);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(button, cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(cx.did_prompt_for_new_path(), "{button}");
        let chosen = target.clone();
        cx.simulate_new_path_selection(move |_| Some(chosen));
        cx.run_until_parked();

        assert!(target.exists(), "{button}");
        let (role, message) = export_message(cx, handle).unwrap();
        assert_eq!(role, Role::Status);
        assert_eq!(message, format!("Saved 1 item to {}", target.display()));
    }
}

#[gpui_kit::test]
fn cancelling_the_save_dialog_says_nothing_and_writes_nothing(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_settings(cx, &path).unwrap();
    let before = std::fs::read_dir(temporary.path()).unwrap().count();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("export-json", cx);
        window.render_frame(cx);
        assert_eq!(window.find("export-csv").disabled(), Some(true));
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();

    assert_eq!(export_message(cx, handle), None);
    assert_eq!(std::fs::read_dir(temporary.path()).unwrap().count(), before);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_ne!(window.find("export-csv").disabled(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn choosing_the_library_itself_is_refused(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_settings(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("export-backup", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let chosen = path.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    cx.run_until_parked();

    let (role, message) = export_message(cx, handle).unwrap();
    assert_eq!(role, Role::Alert);
    assert!(message.contains("is the library Loregalia is using"));
    assert_eq!(
        items::all(&Database::open(&path).unwrap()).unwrap().len(),
        1
    );
}

fn seed_backup(library: &Path, backup: &Path) -> CoreResult<()> {
    let database = Database::open(library)?;
    let dune = items::create(&database, MediaKind::Movie, "Dune", Some(2021))?;
    items::create(&database, MediaKind::Book, "Piranesi", None)?;
    lists::create(&database, "Autumn")?;
    export::save(library, export::Format::Backup, backup)?;
    items::delete(&database, &dune.id)?;
    Ok(())
}

fn choose_backup(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    chosen: Option<PathBuf>,
) -> Result<bool> {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("restore-backup", cx);
    })?;
    cx.run_until_parked();
    let asked = cx.did_prompt_for_paths();
    cx.simulate_path_prompt_response(move |_| chosen.map(|path| vec![path]));
    cx.run_until_parked();
    Ok(asked)
}

fn scroll_down(window: &mut Window, cx: &mut gpui_kit::App, id: &'static str) {
    window.scroll(
        id,
        gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.0), px(-2_000.0))),
        cx,
    );
    window.render_frame(cx);
}

fn click(cx: &mut TestAppContext, handle: AnyWindowHandle, id: &'static str) -> Result<()> {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })?;
    cx.run_until_parked();
    Ok(())
}

fn label_of(cx: &mut TestAppContext, handle: AnyWindowHandle, id: &'static str) -> Option<String> {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id)?.label().map(str::to_owned)
    })
    .ok()
    .flatten()
}

fn stored_titles(path: &Path) -> CoreResult<Vec<String>> {
    let mut titles: Vec<String> = items::all(&Database::open(path)?)?
        .into_iter()
        .map(|item| item.title)
        .collect();
    titles.sort();
    Ok(titles)
}

#[gpui_kit::test]
fn a_backup_is_restored_only_after_saying_what_it_replaces(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let backup = temporary.path().join("copy.db");
    seed_backup(&path, &backup).unwrap();
    let handle = open_settings(cx, &path).unwrap();

    assert!(choose_backup(cx, handle, Some(backup)).unwrap());

    assert_eq!(
        label_of(cx, handle, "restore-confirmation").unwrap(),
        "Replace your 1 item and 1 list with the 2 items and 1 list in \"copy.db\"?"
    );
    assert_eq!(stored_titles(&path).unwrap(), ["Piranesi"]);

    click(cx, handle, "confirm-restore").unwrap();

    let (role, message) = export_message(cx, handle).unwrap();
    assert_eq!(role, Role::Status);
    assert!(message.starts_with("Restored 2 items and 1 list. The library you had is kept as "));
    assert!(message.contains("loregalia-before-restore-"));
    assert_eq!(stored_titles(&path).unwrap(), ["Dune", "Piranesi"]);
    let kept = PathBuf::from(message.split(" is kept as ").last().unwrap());
    assert_eq!(stored_titles(&kept).unwrap(), ["Piranesi"]);

    click(cx, handle, "all-items").unwrap();
    assert_eq!(label_of(cx, handle, "page-count").unwrap(), "2");
}

#[gpui_kit::test]
fn cancelling_a_restore_changes_nothing(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let backup = temporary.path().join("copy.db");
    seed_backup(&path, &backup).unwrap();
    let handle = open_settings(cx, &path).unwrap();

    choose_backup(cx, handle, None).unwrap();
    assert_eq!(label_of(cx, handle, "restore-confirmation"), None);
    assert_eq!(export_message(cx, handle), None);

    choose_backup(cx, handle, Some(backup.clone())).unwrap();
    click(cx, handle, "cancel-restore").unwrap();
    assert_eq!(label_of(cx, handle, "restore-confirmation"), None);

    choose_backup(cx, handle, Some(backup.clone())).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
    })
    .unwrap();
    assert_eq!(label_of(cx, handle, "restore-confirmation"), None);

    choose_backup(cx, handle, Some(backup)).unwrap();
    click(cx, handle, "all-items").unwrap();
    click(cx, handle, "settings-button").unwrap();
    assert_eq!(label_of(cx, handle, "restore-confirmation"), None);

    assert_eq!(stored_titles(&path).unwrap(), ["Piranesi"]);
    assert_eq!(std::fs::read_dir(temporary.path()).unwrap().count(), 2);
}

#[gpui_kit::test]
fn a_backup_chosen_after_leaving_settings_asks_nothing(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let backup = temporary.path().join("copy.db");
    seed_backup(&path, &backup).unwrap();
    let handle = open_settings(cx, &path).unwrap();

    click(cx, handle, "restore-backup").unwrap();
    click(cx, handle, "all-items").unwrap();
    cx.simulate_path_prompt_response(move |_| Some(vec![backup]));
    cx.run_until_parked();

    assert_eq!(label_of(cx, handle, "page-count").unwrap(), "1");
    click(cx, handle, "settings-button").unwrap();
    assert_eq!(label_of(cx, handle, "restore-confirmation"), None);
}

#[gpui_kit::test]
fn only_one_library_action_runs_at_a_time(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Movie, "Dune", Some(2021)).unwrap();
    let handle = open_settings(cx, &path).unwrap();

    click(cx, handle, "restore-backup").unwrap();

    assert_eq!(
        export_message(cx, handle).unwrap(),
        (Role::Status, "Choose a backup".to_owned())
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("export-backup").disabled(), Some(true));
        assert_eq!(window.find("restore-backup").disabled(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_file_that_is_not_a_backup_is_refused_with_the_reason(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let backup = temporary.path().join("copy.db");
    seed_backup(&path, &backup).unwrap();
    let text = temporary.path().join("export.csv");
    std::fs::write(&text, "Type,Title").unwrap();
    let handle = open_settings(cx, &path).unwrap();

    choose_backup(cx, handle, Some(text)).unwrap();

    assert_eq!(label_of(cx, handle, "restore-confirmation"), None);
    let (role, message) = export_message(cx, handle).unwrap();
    assert_eq!(role, Role::Alert);
    assert!(message.contains("not a Loregalia backup"));

    choose_backup(cx, handle, Some(backup.clone())).unwrap();
    std::fs::write(&backup, "changed since").unwrap();
    click(cx, handle, "confirm-restore").unwrap();

    let (role, message) = export_message(cx, handle).unwrap();
    assert_eq!(role, Role::Alert);
    assert!(message.contains("Your library was not changed"));
    assert_eq!(stored_titles(&path).unwrap(), ["Piranesi"]);
}

fn open_damaged(
    cx: &mut TestAppContext,
    damaged_library: Option<PathBuf>,
) -> Result<AnyWindowHandle> {
    open_window(
        cx,
        size(px(1280.0), px(800.0)),
        settings::Theme::Dark,
        None,
        |cx| {
            let mut shell = offline(Shell::new(
                StorageState::Failed("the file is damaged".to_owned()),
                None,
                settings::Theme::Dark,
                memory_secrets(),
                cx,
            ));
            shell.offer_restore(damaged_library);
            shell
        },
    )
}

#[gpui_kit::test]
fn a_damaged_library_can_be_replaced_by_a_backup(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let backup = temporary.path().join("copy.db");
    seed_backup(&path, &backup).unwrap();
    std::fs::write(&path, "ruined").unwrap();
    let handle = open_damaged(cx, Some(path.clone())).unwrap();

    choose_backup(cx, handle, Some(backup)).unwrap();
    assert_eq!(
        label_of(cx, handle, "restore-confirmation").unwrap(),
        "Restore 2 items and 1 list from \"copy.db\"?"
    );
    click(cx, handle, "confirm-restore").unwrap();

    let (role, message) = export_message(cx, handle).unwrap();
    assert_eq!(role, Role::Status);
    assert!(message.contains("start it again"));
    assert_eq!(stored_titles(&path).unwrap(), ["Dune", "Piranesi"]);
    let kept = PathBuf::from(message.split(" is kept as ").last().unwrap());
    assert_eq!(std::fs::read(kept).unwrap(), b"ruined");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("storage-error").is_none());
        assert!(window.try_find("restore-backup").is_none());
        assert!(window.find("close-app").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_library_that_is_not_damaged_offers_no_backup(cx: &mut TestAppContext) {
    let handle = open_damaged(cx, None).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("storage-error").visible());
        assert!(window.try_find("restore-backup").is_none());
    })
    .unwrap();
}

fn seed_timed(
    path: &Path,
    kind: MediaKind,
    title: &str,
    minutes: u32,
    genre: &str,
) -> CoreResult<items::Item> {
    let item = seed_lookup(path, kind, title, Source::TvMaze, title)?;
    let database = Database::open(path)?;
    let data = items::SourceData {
        title: title.to_owned(),
        release_year: Some(2020),
        cover_url: None,
        details: Some(Details {
            minutes: Some(minutes),
            genres: vec![genre.to_owned()],
            ..Details::default()
        }),
    };
    items::apply_refresh(&database, &item.id, data, "2026-11-25T00:00:00.000Z")?;
    Ok(item)
}

fn open_pick(cx: &mut TestAppContext, path: &Path) -> Result<AnyWindowHandle> {
    let handle = open_library(cx, path)?;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("pick-button", cx);
        window.render_frame(cx);
    })?;
    Ok(handle)
}

fn picked<'a>(window: &Window, seeded: &'a [items::Item]) -> Vec<&'a str> {
    seeded
        .iter()
        .filter(|item| window.try_find(format!("pick-card-{}", item.id)).is_some())
        .map(|item| item.id.as_str())
        .collect()
}

#[gpui_kit::test]
fn pick_for_me_offers_three_waiting_items_with_reasons(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded: Vec<items::Item> = (0..7)
        .map(|n| seed_timed(&path, MediaKind::Movie, &format!("Film {n}"), 100, "Drama").unwrap())
        .collect();
    let done = seed_timed(&path, MediaKind::Movie, "Seen", 100, "Drama").unwrap();
    seed_status(&path, &done.id, "movie-done").unwrap();
    let handle = open_pick(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        assert_eq!(picked(window, &seeded).len(), 3);
        assert!(window.try_find(format!("pick-card-{}", done.id)).is_none());
        assert_eq!(
            window.find("pick-count").label(),
            Some("1 to 3 of 7 that fit")
        );

        window.click("pick-time-120", cx);
        window.render_frame(cx);
        for id in picked(window, &seeded) {
            let reasons = window.find(format!("pick-reasons-{id}"));
            assert!(
                reasons
                    .label()
                    .is_some_and(|text| text.starts_with("1 h 40 min, fits your 2 h"))
            );
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn show_others_never_repeats_until_all_were_seen(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded: Vec<items::Item> = (0..7)
        .map(|n| seed_timed(&path, MediaKind::Movie, &format!("Film {n}"), 100, "Drama").unwrap())
        .collect();
    let handle = open_pick(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        let mut seen: Vec<String> = Vec::new();
        for expected in [3, 3, 1] {
            let now: Vec<String> = picked(window, &seeded)
                .into_iter()
                .map(str::to_owned)
                .collect();
            assert_eq!(now.len(), expected);
            assert!(now.iter().all(|id| !seen.contains(id)));
            seen.extend(now);
            window.click("pick-others", cx);
            window.render_frame(cx);
        }
        assert_eq!(seen.len(), 7);
        assert_eq!(picked(window, &seeded).len(), 3);
    })
    .unwrap();
}

#[gpui_kit::test]
fn starting_a_pick_changes_its_status_and_keeps_the_card(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let game = seed_timed(&path, MediaKind::Game, "Game", 600, "Puzzle").unwrap();
    let handle = open_pick(cx, &path).unwrap();
    let start = format!("pick-start-{}", game.id);

    cx.update_window(handle, |_, window, cx| {
        assert_eq!(
            window.find("pick-count").label(),
            Some("The only one that fits")
        );
        assert_eq!(window.find("pick-others").disabled(), Some(true));
        window.click(start.clone(), cx);
        window.render_frame(cx);
        assert!(window.try_find("detail-panel").is_none());
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(start).disabled(), Some(true));
        window.click("pick-button", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("pick-empty").label(),
            Some("Nothing is waiting")
        );
    })
    .unwrap();
    let stored = items::get(&Database::open(&path).unwrap(), &game.id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.status_id, "game-active");
}

#[gpui_kit::test]
fn kind_time_and_genre_narrow_the_pick_and_can_be_reset(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let movie = seed_timed(&path, MediaKind::Movie, "Film", 100, "Drama").unwrap();
    let show = seed_timed(&path, MediaKind::Show, "Show", 50, "Comedy").unwrap();
    let handle = open_pick(cx, &path).unwrap();
    let card = |item: &items::Item| format!("pick-card-{}", item.id);

    cx.update_window(handle, |_, window, cx| {
        window.click("pick-kind-show", cx);
        window.render_frame(cx);
        assert!(window.find(card(&show)).visible());
        assert!(window.try_find(card(&movie)).is_none());
        assert!(window.try_find("pick-genre-Drama").is_none());

        window.click("pick-kind-any", cx);
        window.render_frame(cx);
        window.click("pick-genre-Drama", cx);
        window.render_frame(cx);
        assert!(window.find(card(&movie)).visible());
        assert!(window.try_find(card(&show)).is_none());

        window.click("pick-time-30", cx);
        window.render_frame(cx);
        assert_eq!(window.find("pick-empty").label(), Some("Nothing fits"));
        window.click("pick-reset", cx);
        window.render_frame(cx);
        assert!(window.find(card(&movie)).visible());
        assert!(window.find(card(&show)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_pick_opens_its_details_and_can_be_edited_from_there(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let movie = seed_timed(&path, MediaKind::Movie, "Film", 100, "Drama").unwrap();
    let handle = open_pick(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.click(format!("pick-card-{}", movie.id), cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Film"));
        window.click(format!("item-edit-{}", movie.id), cx);
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
        window.click("cancel-item", cx);
        window.render_frame(cx);
        assert!(window.find("pick-screen").visible());
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("detail-panel").is_none());

        window.click("all-items", cx);
        window.render_frame(cx);
        assert!(window.try_find("pick-screen").is_none());
        assert!(window.find(format!("item-row-{}", movie.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_deleted_pick_disappears_without_breaking_the_page(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let gone = seed_timed(&path, MediaKind::Movie, "Gone", 100, "Drama").unwrap();
    let kept = seed_timed(&path, MediaKind::Movie, "Kept", 100, "Drama").unwrap();
    let handle = open_pick(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.click(format!("pick-card-{}", gone.id), cx);
        window.render_frame(cx);
        window.click(format!("item-delete-{}", gone.id), cx);
        window.render_frame(cx);
        window.click("confirm-item-delete", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("pick-screen").visible());
        assert!(window.try_find(format!("pick-card-{}", gone.id)).is_none());
        assert!(window.find(format!("pick-card-{}", kept.id)).visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn pick_for_me_works_in_the_rail_and_from_the_keyboard(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let movie = seed_timed(&path, MediaKind::Movie, "Film", 100, "Drama").unwrap();
    let handle = open_shell(
        cx,
        size(px(960.0), px(700.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("pick-button", cx);
        window.render_frame(cx);
        let card = format!("pick-card-{}", movie.id);
        for _ in 0..60 {
            if window.find(card.clone()).focused() == Some(true) {
                break;
            }
            window.press("tab", cx);
            window.render_frame(cx);
        }
        assert_eq!(window.find(card).focused(), Some(true));
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(window.find("detail-title").label(), Some("Film"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn shortcuts_work_after_every_way_out_of_a_form(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let list = seed_lists(&path, &["Queue"]).unwrap().remove(0);
    let item = seed_item(&path, MediaKind::Book, "Piranesi", None).unwrap();
    add_membership(&path, &list.id, &item.id).unwrap();
    let handle = open_library(cx, &path).unwrap();
    let ways = [
        ("add-item", "cancel-item"),
        ("create-list", "cancel-list"),
        ("rename-list", "save-list"),
        ("delete-list", "cancel-delete"),
    ];

    for (open, leave) in ways {
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(format!("list-row-{}", list.id), cx);
            window.render_frame(cx);
            window.click(open, cx);
            window.render_frame(cx);
            window.click(leave, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            window.press("ctrl-f", cx);
            window.render_frame(cx);
            assert_eq!(
                window.find("library-search").focused(),
                Some(true),
                "{open} then {leave}"
            );
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn shortcuts_work_after_clearing_a_search(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Book, "Piranesi", None).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("library-search", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "zzz");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("clear-filters", cx);
        window.render_frame(cx);
        window.render_frame(cx);
        window.press("ctrl-f", cx);
        window.render_frame(cx);
        assert_eq!(window.find("library-search").focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn something_on_hold_is_resumed_and_the_rest_started(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let paused = seed_timed(&path, MediaKind::Book, "Paused", 100, "Drama").unwrap();
    let planned = seed_timed(&path, MediaKind::Book, "Planned", 100, "Drama").unwrap();
    seed_status(&path, &paused.id, "book-paused").unwrap();
    let handle = open_pick(cx, &path).unwrap();

    cx.update_window(handle, |_, window, _| {
        let label = |item: &items::Item| {
            window
                .find(format!("pick-start-{}", item.id))
                .label()
                .map(str::to_owned)
        };
        assert_eq!(label(&paused).as_deref(), Some("Resume"));
        assert_eq!(label(&planned).as_deref(), Some("Start"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn three_picks_fit_the_default_window(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let seeded: Vec<items::Item> = (0..5)
        .map(|n| seed_timed(&path, MediaKind::Movie, &format!("Film {n}"), 100, "Drama").unwrap())
        .collect();
    let handle = open_pick(cx, &path).unwrap();

    cx.update_window(handle, |_, window, _| {
        for id in picked(window, &seeded) {
            let start = window.find(format!("pick-start-{id}")).bounds();
            assert!(start.origin.y + start.size.height <= px(800.0));
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_chosen_genre_survives_another_spelling_but_not_its_absence(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    for number in 0..2 {
        let title = format!("Show {number}");
        seed_timed(&path, MediaKind::Show, &title, 50, "Science-Fiction").unwrap();
    }
    let film = seed_timed(&path, MediaKind::Movie, "Film", 100, "Science Fiction").unwrap();
    let drama = seed_timed(&path, MediaKind::Movie, "Drama", 100, "Drama").unwrap();
    let book = seed_timed(&path, MediaKind::Book, "Book", 100, "Poetry").unwrap();
    let handle = open_pick(cx, &path).unwrap();
    let card = |item: &items::Item| format!("pick-card-{}", item.id);

    cx.update_window(handle, |_, window, cx| {
        window.click("pick-genre-Science-Fiction", cx);
        window.render_frame(cx);
        window.click("pick-kind-movie", cx);
        window.render_frame(cx);
        assert!(window.find(card(&film)).visible());
        assert!(window.try_find(card(&drama)).is_none());

        window.click("pick-kind-book", cx);
        window.render_frame(cx);
        assert!(window.find(card(&book)).visible());
    })
    .unwrap();
}

fn seed_release(
    path: &Path,
    kind: MediaKind,
    title: &str,
    source: Source,
    details: Details,
) -> CoreResult<items::Item> {
    let item = seed_lookup(path, kind, title, source, title)?;
    let data = items::SourceData {
        title: title.to_owned(),
        release_year: Some(2020),
        cover_url: None,
        details: Some(details),
    };
    let now = loregalia_core::log::timestamp(std::time::SystemTime::now());
    items::apply_refresh(&Database::open(path)?, &item.id, data, &now)?;
    Ok(item)
}

fn released_on(date: &str) -> Details {
    Details {
        release_date: Some(date.to_owned()),
        ..Details::default()
    }
}

#[gpui_kit::test]
fn coming_soon_lists_what_is_awaited_soonest_first(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let later = seed_release(
        &path,
        MediaKind::Game,
        "Later",
        Source::Igdb,
        released_on("2099-06-01"),
    )
    .unwrap();
    let sooner = seed_release(
        &path,
        MediaKind::Movie,
        "Sooner",
        Source::Tmdb,
        released_on("2098-06-01"),
    )
    .unwrap();
    let season = seed_release(
        &path,
        MediaKind::Show,
        "Silo",
        Source::TvMaze,
        Details {
            release_date: Some("2023-05-05".to_owned()),
            next_season: Some(NextSeason {
                number: 4,
                date: "2097-07-09".to_owned(),
            }),
            ended: Some(false),
            ..Details::default()
        },
    )
    .unwrap();
    seed_status(&path, &season.id, "show-done").unwrap();
    let old = seed_release(
        &path,
        MediaKind::Movie,
        "Old",
        Source::Tmdb,
        released_on("2001-01-01"),
    )
    .unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("shelf-coming-soon", cx);
        window.render_frame(cx);
        assert_eq!(window.find("page-title").label(), Some("Coming soon"));
        assert_eq!(window.find("page-count").label(), Some("3"));
        let top = |item: &items::Item| {
            window
                .find(format!("item-row-{}", item.id))
                .bounds()
                .origin
                .y
        };
        assert!(top(&season) < top(&sooner) && top(&sooner) < top(&later));
        assert!(window.try_find(format!("item-row-{}", old.id)).is_none());
        let label = |item: &items::Item| {
            window
                .find(format!("item-upcoming-{}", item.id))
                .label()
                .map(str::to_owned)
        };
        assert_eq!(label(&season).as_deref(), Some("Season 4: out 9 Jul 2097"));
        assert_eq!(label(&sooner).as_deref(), Some("Out 1 Jun 2098"));

        window.click(format!("item-row-{}", season.id), cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("detail-next-season").label(),
            Some("Season 4 on 9 Jul 2097")
        );
        window.click("all-items", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find(format!("item-upcoming-{}", sooner.id))
                .is_none()
        );
        window.click("shelf-finished", cx);
        window.render_frame(cx);
        assert!(window.find(format!("item-row-{}", season.id)).visible());
        assert!(
            window
                .try_find(format!("item-upcoming-{}", season.id))
                .is_none()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_empty_coming_soon_explains_itself(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Book, "Piranesi", Some(2020)).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("shelf-coming-soon", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("empty-state").label(),
            Some("Nothing is coming soon")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn coming_soon_tiles_show_the_date_in_the_grid(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let game = seed_release(
        &path,
        MediaKind::Game,
        "Game",
        Source::Igdb,
        released_on("2099-06-01"),
    )
    .unwrap();
    settings::set_layout(&Database::open(&path).unwrap(), settings::Layout::Grid).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("shelf-coming-soon", cx);
        window.render_frame(cx);
        assert!(window.find(format!("item-tile-{}", game.id)).visible());
        assert_eq!(
            window.find(format!("item-upcoming-{}", game.id)).label(),
            Some("Out 1 Jun 2099")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_delayed_release_moves_when_the_source_says_so(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let game = seed_release(
        &path,
        MediaKind::Game,
        "Game",
        Source::Igdb,
        released_on("2098-06-01"),
    )
    .unwrap();
    let database = Database::open(&path).unwrap();
    let data = game.source_data.clone().unwrap();
    let data = items::SourceData {
        details: Some(released_on("2098-06-01")),
        ..data
    };
    items::apply_refresh(&database, &game.id, data, "2026-01-01T00:00:00.000Z").unwrap();
    drop(database);
    let details: MetadataDetails = Arc::new(|source, id: String| {
        Ok(Candidate {
            details: Some(released_on("2099-12-24")),
            ..detailed(source, &id, "Game")
        })
    });
    let handle = open_with_details(cx, &path, details).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("shelf-coming-soon", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find(format!("item-upcoming-{}", game.id)).label(),
            Some("Out 24 Dec 2099")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_game_with_only_a_year_never_shows_a_made_up_day(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let game = seed_release(
        &path,
        MediaKind::Game,
        "Game",
        Source::Igdb,
        released_on("2099-12-31"),
    )
    .unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("shelf-coming-soon", cx);
        window.render_frame(cx);
        window.click(format!("item-row-{}", game.id), cx);
        window.render_frame(cx);
        for id in [
            format!("item-upcoming-{}", game.id),
            "detail-released".to_owned(),
        ] {
            assert_eq!(window.find(id).label(), Some("Expected in 2099"));
        }
    })
    .unwrap();
}

fn open_with_updates(
    cx: &mut TestAppContext,
    path: &Path,
    log_path: Option<PathBuf>,
    check: UpdateCheck,
) -> Result<AnyWindowHandle> {
    let storage = StorageState::Ready(path.to_path_buf());
    let handle = open_window(
        cx,
        size(px(1280.0), px(1200.0)),
        settings::Theme::Dark,
        None,
        |cx| {
            let mut shell = offline(Shell::new(
                storage,
                log_path,
                settings::Theme::Dark,
                memory_secrets(),
                cx,
            ));
            shell.check_for_updates(check, cx);
            shell
        },
    )?;
    cx.run_until_parked();
    Ok(handle)
}

fn offers(version: &str, asked: &Arc<AtomicUsize>) -> UpdateCheck {
    let version = Version::parse(version);
    let asked = asked.clone();
    Arc::new(move || {
        asked.fetch_add(1, Ordering::SeqCst);
        Ok(version)
    })
}

fn remembered(path: &Path, version: &str) -> CoreResult<()> {
    let database = Database::open(path)?;
    updates::remember(
        &database,
        Version::parse(version),
        std::time::SystemTime::now(),
    )
}

#[gpui_kit::test]
fn a_newer_version_is_offered_and_opens_the_download_page(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let asked = Arc::new(AtomicUsize::new(0));
    let handle = open_with_updates(cx, &path, None, offers("99.1.0", &asked)).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("update-available").label(),
            Some("Version 99.1.0 is available")
        );
        window.click("update-available", cx);
    })
    .unwrap();

    assert_eq!(asked.load(Ordering::SeqCst), 1);
    let database = Database::open(&path).unwrap();
    let known = updates::known(&database, std::time::SystemTime::now()).unwrap();
    assert!(!known.due);
    assert_eq!(known.latest, Version::parse("99.1.0"));
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/ManusolJ/loregalia/releases/latest")
    );
}

#[gpui_kit::test]
fn this_version_or_an_older_one_is_not_offered(cx: &mut TestAppContext) {
    let asked = Arc::new(AtomicUsize::new(0));
    for version in [env!("CARGO_PKG_VERSION"), "0.0.1"] {
        let temporary = TempDir::new().unwrap();
        let path = temporary.path().join("loregalia.db");
        let handle = open_with_updates(cx, &path, None, offers(version, &asked)).unwrap();

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("update-available").is_none(), "{version}");
        })
        .unwrap();
    }
    assert_eq!(asked.load(Ordering::SeqCst), 2);
}

#[gpui_kit::test]
fn a_recent_answer_is_shown_without_asking_again(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    remembered(&path, "99.1.0").unwrap();
    let asked = Arc::new(AtomicUsize::new(0));
    let handle = open_with_updates(cx, &path, None, offers("99.2.0", &asked)).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("update-available").label(),
            Some("Version 99.1.0 is available")
        );
    })
    .unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[gpui_kit::test]
fn the_offer_is_reachable_in_the_rail(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let asked = Arc::new(AtomicUsize::new(0));
    let storage = StorageState::Ready(path);
    let handle = open_window(
        cx,
        size(px(960.0), px(600.0)),
        settings::Theme::Dark,
        None,
        |cx| {
            let mut shell = offline(Shell::new(
                storage,
                None,
                settings::Theme::Dark,
                memory_secrets(),
                cx,
            ));
            shell.check_for_updates(offers("99.1.0", &asked), cx);
            shell
        },
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("update-available").visible());
        assert!(window.find("about-button").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn turned_off_nothing_is_asked_and_nothing_is_offered(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    settings::set_update_checks(&Database::open(&path).unwrap(), false).unwrap();
    let asked = Arc::new(AtomicUsize::new(0));
    let handle = open_with_updates(cx, &path, None, offers("99.1.0", &asked)).unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), 0);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("update-available").is_none());
        window.click("settings-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("update-message").is_none());
        window.click("check-updates", cx);
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(asked.load(Ordering::SeqCst), 1);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("update-message").label(),
            Some("Version 99.1.0 is available")
        );
        assert!(window.try_find("update-available").is_none());
        window.click("get-update", cx);
    })
    .unwrap();
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/ManusolJ/loregalia/releases/latest")
    );
}

#[gpui_kit::test]
fn the_switch_hides_the_offer_and_is_remembered(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let asked = Arc::new(AtomicUsize::new(0));
    let handle = open_with_updates(cx, &path, None, offers("99.1.0", &asked)).unwrap();

    for enabled in [false, true] {
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("settings-button", cx);
            window.render_frame(cx);
            window.click("update-checks", cx);
        })
        .unwrap();
        cx.run_until_parked();

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.try_find("update-available").is_some(), enabled);
        })
        .unwrap();
        let database = Database::open(&path).unwrap();
        assert_eq!(settings::update_checks(&database).unwrap(), enabled);
    }
}

#[gpui_kit::test]
fn a_failed_check_is_silent_until_asked_for(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let log_path = temporary.path().join("loregalia.log");
    let handle = open_with_updates(
        cx,
        &path,
        Some(log_path.clone()),
        Arc::new(|| Err(Error::ConnectionFailed)),
    )
    .unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("update-available").is_none());
        window.click("settings-button", cx);
        window.render_frame(cx);
        assert!(window.try_find("update-message").is_none());
        window.click("check-updates", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let message = window.find("update-message");
        assert_eq!(message.role(), Some(Role::Alert));
        assert_eq!(
            message.label(),
            Some("Could not check for updates. Try again later.")
        );
    })
    .unwrap();
    let log = std::fs::read_to_string(&log_path).unwrap();
    assert!(log.contains("Could not check for updates"));
    let database = Database::open(&path).unwrap();
    assert!(
        updates::known(&database, std::time::SystemTime::now())
            .unwrap()
            .due
    );
}

#[gpui_kit::test]
fn checking_by_hand_says_when_nothing_is_newer(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let asked = Arc::new(AtomicUsize::new(0));
    let handle = open_with_updates(cx, &path, None, offers("0.0.1", &asked)).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-button", cx);
        window.render_frame(cx);
        window.click("check-updates", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("update-message").label(),
            Some("You have the newest version.")
        );
        assert!(window.try_find("get-update").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn without_a_working_database_nothing_is_asked(cx: &mut TestAppContext) {
    let asked = Arc::new(AtomicUsize::new(0));
    let check = offers("99.1.0", &asked);
    open_window(
        cx,
        size(px(1280.0), px(800.0)),
        settings::Theme::Dark,
        None,
        |cx| {
            let mut shell = offline(Shell::new(
                StorageState::Failed("broken".to_owned()),
                None,
                settings::Theme::Dark,
                memory_secrets(),
                cx,
            ));
            shell.check_for_updates(check, cx);
            shell
        },
    )
    .unwrap();
    cx.run_until_parked();

    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

fn open_as_the_app_does(cx: &mut TestAppContext, path: &Path) -> Result<AnyWindowHandle> {
    let storage = StorageState::Ready(path.to_path_buf());
    let handle = cx.update(|cx| {
        loregalia_app::init(cx, settings::Theme::Dark);
        loregalia_app::use_cover_cache(&storage, cx);
        let options = loregalia_app::window_options(None, cx);
        let (window, _) = gpui_kit::open_window(options, cx, |window, cx| {
            let shell = cx.new(|cx| {
                let secrets = memory_secrets();
                offline(Shell::new(
                    storage,
                    None,
                    settings::Theme::Dark,
                    secrets,
                    cx,
                ))
            });
            shell.update(cx, |shell, cx| shell.follow_system_theme(window, cx));
            loregalia_app::finish_before_closing(&shell, window, cx);
            shell
        })?;

        Result::<AnyWindowHandle>::Ok(window)
    })?;
    cx.run_until_parked();

    Ok(handle)
}

fn close_window(cx: &mut TestAppContext, handle: AnyWindowHandle) -> bool {
    gpui_kit::VisualTestContext::from_window(handle, cx).simulate_close()
}

#[gpui_kit::test]
fn closing_right_after_a_change_saves_it_and_the_window_place(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_as_the_app_does(cx, &path).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-status-{}-movie-done", item.id), cx);
    })
    .unwrap();

    assert!(!close_window(cx, handle));
    assert_eq!(cx.windows().len(), 1);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(100));
    cx.run_until_parked();

    assert!(cx.windows().is_empty());
    let database = Database::open(&path).unwrap();
    let saved = items::get(&database, &item.id).unwrap().unwrap();
    assert_eq!(saved.status_id, "movie-done");
    let placement = loregalia_core::window::placement(&database).unwrap();
    assert!(placement.is_some());
}

#[gpui_kit::test]
fn a_window_closes_even_when_nothing_can_be_saved(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_as_the_app_does(cx, &path).unwrap();
    break_database(&path).unwrap();

    close_window(cx, handle);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(100));
    cx.run_until_parked();

    assert!(cx.windows().is_empty());
}

#[gpui_kit::test]
fn the_last_of_several_quick_choices_wins(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_library(cx, &path).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        for status in ["done", "active", "paused", "planned", "dropped"] {
            window.click(format!("item-status-{}-movie-{status}", item.id), cx);
        }
    })
    .unwrap();
    cx.run_until_parked();

    let saved = items::get(&Database::open(&path).unwrap(), &item.id).unwrap();
    assert_eq!(saved.unwrap().status_id, "movie-dropped");
}

#[gpui_kit::test]
fn results_of_a_cancelled_search_never_reach_the_next_form(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let search: MetadataSearch = Arc::new(|_, query| {
        Ok(vec![Candidate {
            external_id: if query == "dune" { "1" } else { "2" }.to_owned(),
            ..found_movie()
        }])
    });
    let handle = open_shell_with_search(
        cx,
        size(px(1280.0), px(800.0)),
        StorageState::Ready(path),
        None,
        search,
    )
    .unwrap();
    cx.run_until_parked();
    for query in ["dune", "arrival"] {
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("add-item", cx);
            window.render_frame(cx);
            window.input(query, cx);
            window.press("enter", cx);
            if query == "dune" {
                window.press("escape", cx);
            }
        })
        .unwrap();
    }
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("search-result-tmdb-2").visible());
        assert!(window.try_find("search-result-tmdb-1").is_none());
    })
    .unwrap();
}

struct UnreadableStore(keys::MemoryStore);

impl keys::SecretStore for UnreadableStore {
    fn read(&self, _name: &str) -> CoreResult<Option<String>> {
        Err(Error::SecretStore("locked".to_owned()))
    }

    fn write(&self, name: &str, secret: &str) -> CoreResult<()> {
        self.0.write(name, secret)
    }

    fn erase(&self, name: &str) -> CoreResult<()> {
        self.0.erase(name)
    }
}

#[gpui_kit::test]
fn keys_that_could_not_be_read_are_explained_and_never_erased(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let store = Arc::new(UnreadableStore(keys::MemoryStore::default()));
    keys::SecretStore::write(store.as_ref(), "igdb_client_id", "kept").unwrap();
    let handle = open_shell_with_secrets(cx, StorageState::Ready(path), store.clone()).unwrap();
    cx.run_until_parked();
    click(cx, handle, "settings-button").unwrap();
    assert!(
        label_of(cx, handle, "keys-unread")
            .unwrap()
            .contains("locked")
    );

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        scroll_down(window, cx, "page-scroll");
    })
    .unwrap();
    click(cx, handle, "tmdb-key-input").unwrap();
    cx.simulate_input(handle, "new-token");
    click(cx, handle, "save-keys").unwrap();

    let stored = keys::ApiKeys::load(&store.0).unwrap();
    assert_eq!(stored.tmdb_token.as_deref(), Some("new-token"));
    assert_eq!(stored.igdb_client_id.as_deref(), Some("kept"));
}

#[gpui_kit::test]
fn a_wrong_year_says_what_to_type(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let handle = open_library(cx, &path).unwrap();
    click(cx, handle, "add-item").unwrap();
    click(cx, handle, "item-title-input").unwrap();
    cx.simulate_input(handle, "Dune");
    click(cx, handle, "item-year-input").unwrap();
    cx.simulate_input(handle, "20211");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("item-year-invalid").role(), Some(Role::Alert));
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(window.find("item-editor").visible());
        window.press("backspace", cx);
        window.render_frame(cx);
        assert!(window.try_find("item-year-invalid").is_none());
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let stored = items::all(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(stored[0].release_year, Some(2021));
}

#[gpui_kit::test]
fn only_hand_typed_items_can_change_kind_and_lost_seasons_are_announced(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let typed = seed_item(&path, MediaKind::Show, "Dark", None).unwrap();
    seed_season(&path, &typed.id, 1).unwrap();
    let found = seed_cover_item(&path, "Severance").unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", found.id), cx);
        window.render_frame(cx);
        window.click(format!("item-edit-{}", found.id), cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("item-kind-fixed").label(),
            Some("Show from TVmaze")
        );
        assert!(window.try_find("item-kind-movie").is_none());
        window.press("escape", cx);
        window.render_frame(cx);

        window.click(format!("item-row-{}", typed.id), cx);
        window.render_frame(cx);
        window.click(format!("item-edit-{}", typed.id), cx);
        window.render_frame(cx);
        assert!(window.try_find("item-kind-seasons").is_none());
        window.click("item-kind-movie", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("item-kind-seasons").label(),
            Some("Saving deletes its 1 season")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn cancelling_a_delete_returns_to_the_same_details(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        for leave in ["enter", "escape"] {
            window.click(format!("item-delete-{}", item.id), cx);
            window.render_frame(cx);
            assert_eq!(window.find("cancel-item-delete").focused(), Some(true));
            window.press(leave, cx);
            window.render_frame(cx);
            assert!(window.try_find("item-delete-confirmation").is_none());
            assert_eq!(window.find("detail-title").label(), Some("Dune"));
            assert_eq!(window.find("detail-panel").focused(), Some(true));
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn every_page_opens_at_its_top(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let handle = open_library(cx, &path).unwrap();
    click(cx, handle, "settings-button").unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let top = window.find("form-heading").bounds().origin.y;
        scroll_down(window, cx, "page-scroll");
        assert!(window.find("form-heading").bounds().origin.y < top);
        window.click("about-button", cx);
        window.render_frame(cx);
        window.render_frame(cx);
        let heading = window.find("form-heading");
        assert_eq!(heading.label(), Some("About Loregalia"));
        assert_eq!(heading.bounds().origin.y, top);
    })
    .unwrap();
}

#[gpui_kit::test]
fn tabbing_through_the_details_keeps_the_focused_control_in_view(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", None).unwrap();
    for number in 1..=6 {
        seed_season(&path, &show.id, number).unwrap();
    }
    let handle = open_shell(
        cx,
        size(px(1280.0), px(600.0)),
        StorageState::Ready(path),
        None,
    )
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        let delete = format!("item-delete-{}", show.id);
        assert!(tab_to(window, cx, &delete) < 60);
        window.render_frame(cx);

        let view = window.find("detail-scroll").bounds();
        let button = window.find(delete).bounds();
        assert!(button.bottom() <= view.bottom(), "{button:?} in {view:?}");
        assert!(button.top() >= view.top());
    })
    .unwrap();
}

#[gpui_kit::test]
fn shortcuts_work_after_the_focused_button_is_gone(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", None).unwrap();
    let season = seed_season(&path, &show.id, 1).unwrap();
    let handle = open_library(cx, &path).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        assert!(tab_to(window, cx, &format!("season-status-{}", season.id)) < 60);
        window.press("enter", cx);
        window.render_frame(cx);
        let watched = format!("season-set-status-{}-show-done", season.id);
        assert!(tab_to(window, cx, &watched) < 20);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        window.press("ctrl-f", cx);
        window.render_frame(cx);
        assert_eq!(window.find("library-search").focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn tabbing_through_many_seasons_keeps_each_one_in_view(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let show = seed_item(&path, MediaKind::Show, "Dark", None).unwrap();
    let seasons: Vec<seasons::Season> = (1..=25)
        .map(|number| seed_season(&path, &show.id, number).unwrap())
        .collect();
    let handle = open_library(cx, &path).unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", show.id), cx);
        window.render_frame(cx);
        for season in [&seasons[2], &seasons[14], &seasons[24]] {
            let id = format!("season-delete-{}", season.id);
            assert!(tab_to(window, cx, &id) < 60);
            window.render_frame(cx);
            let view = window.find("detail-scroll").bounds();
            let button = window.find(id).bounds();
            assert!(button.top() >= view.top(), "{button:?} in {view:?}");
            assert!(button.bottom() <= view.bottom(), "{button:?} in {view:?}");
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn pressing_the_title_bar_keeps_the_text_field_focused(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let handle = open_library(cx, &path).unwrap();
    click(cx, handle, "add-item").unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("metadata-search-input").focused(), Some(true));
        window.click_at("window-controls", gpui_kit::point(px(2.0), px(4.0)), cx);
        window.render_frame(cx);
        assert_eq!(window.find("metadata-search-input").focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_far_year_from_a_source_does_not_block_other_edits(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "100 Years", Some(2115)).unwrap();
    let handle = open_library(cx, &path).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
        window.click(format!("item-edit-{}", item.id), cx);
        window.render_frame(cx);
        assert!(window.try_find("item-year-invalid").is_none());
    })
    .unwrap();
    cx.simulate_input(handle, "One Hundred Years");
    click(cx, handle, "save-item").unwrap();

    assert_eq!(stored_titles(&path).unwrap(), ["One Hundred Years"]);
}

#[gpui_kit::test]
fn a_change_made_after_closing_started_is_saved_too(cx: &mut TestAppContext) {
    let temporary = TempDir::new().unwrap();
    let path = temporary.path().join("loregalia.db");
    let item = seed_item(&path, MediaKind::Movie, "Dune", None).unwrap();
    let handle = open_as_the_app_does(cx, &path).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("item-row-{}", item.id), cx);
        window.render_frame(cx);
    })
    .unwrap();

    close_window(cx, handle);
    cx.update_window(handle, |_, window, cx| {
        window.click(format!("item-status-{}-movie-done", item.id), cx);
    })
    .unwrap();
    for _ in 0..10 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
    }

    assert!(cx.windows().is_empty());
    let saved = items::get(&Database::open(&path).unwrap(), &item.id).unwrap();
    assert_eq!(saved.unwrap().status_id, "movie-done");
}
