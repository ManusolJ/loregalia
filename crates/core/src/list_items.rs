use crate::items::{self, Item};
use crate::library::fold;
use crate::{Database, Result};
use rusqlite::{OptionalExtension, Row, params};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Membership {
    pub list_id: String,
    pub item_id: String,
    pub position: i32,
}

impl Membership {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            list_id: row.get(0)?,
            item_id: row.get(1)?,
            position: row.get(2)?,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sort {
    Manual,
    Title,
    Year,
}

impl Sort {
    pub const ALL: [Self; 3] = [Self::Manual, Self::Title, Self::Year];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Title => "title",
            Self::Year => "year",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Manual => "Manual",
            Self::Title => "Title",
            Self::Year => "Year",
        }
    }
}

pub fn sort_items(items: &mut [&Item], sort: Sort) {
    match sort {
        Sort::Manual => {}
        Sort::Title => items.sort_by_cached_key(|item| fold(&item.title)),
        Sort::Year => items.sort_by_key(|item| match item.release_year {
            Some(year) => (0, year),
            None => (1, 0),
        }),
    }
}

pub fn memberships(database: &Database) -> Result<Vec<Membership>> {
    database.select(
        "SELECT list_id, item_id, position FROM list_items ORDER BY list_id, position",
        [],
        Membership::from_row,
    )
}

fn position(database: &Database, list_id: &str, item_id: &str) -> Result<Option<i32>> {
    Ok(database
        .connection()
        .query_row(
            "SELECT position FROM list_items WHERE list_id = ?1 AND item_id = ?2",
            params![list_id, item_id],
            |row| row.get(0),
        )
        .optional()?)
}

fn previous(database: &Database, list_id: &str, position: i32) -> Result<Option<(String, i32)>> {
    Ok(database
        .connection()
        .query_row(
            "SELECT item_id, position FROM list_items
             WHERE list_id = ?1 AND position < ?2
             ORDER BY position DESC LIMIT 1",
            params![list_id, position],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

fn next(database: &Database, list_id: &str, position: i32) -> Result<Option<(String, i32)>> {
    Ok(database
        .connection()
        .query_row(
            "SELECT item_id, position FROM list_items
             WHERE list_id = ?1 AND position > ?2
             ORDER BY position ASC LIMIT 1",
            params![list_id, position],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

fn swap(
    database: &Database,
    list_id: &str,
    first_item: &str,
    first_position: i32,
    second_item: &str,
    second_position: i32,
) -> Result<()> {
    database.connection().execute(
        "UPDATE list_items
         SET position = CASE item_id
             WHEN ?1 THEN ?3
             WHEN ?2 THEN ?4
         END
         WHERE list_id = ?5 AND item_id IN (?1, ?2)",
        params![
            first_item,
            second_item,
            second_position,
            first_position,
            list_id
        ],
    )?;

    Ok(())
}

pub fn move_up(database: &Database, list_id: &str, item_id: &str) -> Result<bool> {
    let transaction = database.transaction()?;
    let Some(position) = position(database, list_id, item_id)? else {
        return Ok(false);
    };
    let Some((previous_id, previous_position)) = previous(database, list_id, position)? else {
        return Ok(false);
    };

    swap(
        database,
        list_id,
        item_id,
        position,
        &previous_id,
        previous_position,
    )?;
    transaction.commit()?;

    Ok(true)
}

pub fn move_down(database: &Database, list_id: &str, item_id: &str) -> Result<bool> {
    let transaction = database.transaction()?;
    let Some(position) = position(database, list_id, item_id)? else {
        return Ok(false);
    };
    let Some((next_id, next_position)) = next(database, list_id, position)? else {
        return Ok(false);
    };

    swap(
        database,
        list_id,
        item_id,
        position,
        &next_id,
        next_position,
    )?;
    transaction.commit()?;

    Ok(true)
}

pub fn move_to_top(database: &Database, list_id: &str, item_id: &str) -> Result<bool> {
    let changed = database.connection().execute(
        "UPDATE list_items
         SET position = (SELECT MIN(position) - 1 FROM list_items WHERE list_id = ?1)
         WHERE list_id = ?1 AND item_id = ?2
           AND position > (SELECT MIN(position) FROM list_items WHERE list_id = ?1)",
        params![list_id, item_id],
    )?;

    Ok(changed > 0)
}

pub fn move_to_bottom(database: &Database, list_id: &str, item_id: &str) -> Result<bool> {
    let changed = database.connection().execute(
        "UPDATE list_items
         SET position = (SELECT MAX(position) + 1 FROM list_items WHERE list_id = ?1)
         WHERE list_id = ?1 AND item_id = ?2
           AND position < (SELECT MAX(position) FROM list_items WHERE list_id = ?1)",
        params![list_id, item_id],
    )?;

    Ok(changed > 0)
}

pub fn add(database: &Database, list_id: &str, item_id: &str) -> Result<bool> {
    let changed = database.connection().execute(
        "INSERT INTO list_items (list_id, item_id, position)
         SELECT ?1, ?2, COALESCE(MAX(position) + 1, 0)
         FROM list_items WHERE list_id = ?1
         ON CONFLICT (list_id, item_id) DO NOTHING",
        params![list_id, item_id],
    )?;

    Ok(changed > 0)
}

pub fn remove(database: &Database, list_id: &str, item_id: &str) -> Result<bool> {
    let changed = database.connection().execute(
        "DELETE FROM list_items WHERE list_id = ?1 AND item_id = ?2",
        params![list_id, item_id],
    )?;

    Ok(changed > 0)
}

pub fn all(database: &Database, list_id: &str) -> Result<Vec<Item>> {
    database.select(
        &format!(
            "SELECT {} FROM list_items
             JOIN items ON items.id = list_items.item_id
             WHERE list_items.list_id = ?1
             ORDER BY list_items.position, list_items.rowid",
            items::COLUMNS
        ),
        [list_id],
        Item::from_row,
    )
}

#[cfg(test)]
mod tests {
    use super::{
        Membership, Sort, add, all, memberships, move_down, move_to_bottom, move_to_top, move_up,
        remove, sort_items,
    };
    use crate::media::MediaKind;
    use crate::{Database, items, lists};

    fn database() -> Database {
        Database::open_in_memory().unwrap()
    }

    fn titles(database: &Database, list_id: &str) -> Vec<String> {
        all(database, list_id)
            .unwrap()
            .into_iter()
            .map(|item| item.title)
            .collect()
    }

    #[test]
    fn moving_an_item_up_swaps_it_with_the_previous_one() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let first = items::create(&database, MediaKind::Movie, "A", None).unwrap();
        let second = items::create(&database, MediaKind::Book, "B", None).unwrap();
        let third = items::create(&database, MediaKind::Game, "C", None).unwrap();
        add(&database, &list.id, &first.id).unwrap();
        add(&database, &list.id, &second.id).unwrap();
        add(&database, &list.id, &third.id).unwrap();

        assert!(move_up(&database, &list.id, &third.id).unwrap());

        assert_eq!(titles(&database, &list.id), ["A", "C", "B"]);
        let positions: Vec<i32> = memberships(&database)
            .unwrap()
            .into_iter()
            .filter(|membership| membership.list_id == list.id)
            .map(|membership| membership.position)
            .collect();
        assert_eq!(positions, [0, 1, 2]);
    }

    #[test]
    fn moving_an_item_down_swaps_it_with_the_next_one() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let first = items::create(&database, MediaKind::Movie, "A", None).unwrap();
        let second = items::create(&database, MediaKind::Book, "B", None).unwrap();
        let third = items::create(&database, MediaKind::Game, "C", None).unwrap();
        add(&database, &list.id, &first.id).unwrap();
        add(&database, &list.id, &second.id).unwrap();
        add(&database, &list.id, &third.id).unwrap();

        assert!(move_down(&database, &list.id, &first.id).unwrap());

        assert_eq!(titles(&database, &list.id), ["B", "A", "C"]);
    }

    #[test]
    fn accented_titles_sort_beside_their_plain_letters() {
        let database = database();
        for title in ["Zebra", "Éclair", "Eagle", "Fog"] {
            items::create(&database, MediaKind::Movie, title, None).unwrap();
        }
        let stored = items::all(&database).unwrap();
        let mut shown: Vec<&items::Item> = stored.iter().collect();

        sort_items(&mut shown, Sort::Title);

        let titles: Vec<&str> = shown.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, ["Eagle", "Éclair", "Fog", "Zebra"]);
    }

    #[test]
    fn an_item_moves_straight_to_either_end() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let other = lists::create(&database, "Other").unwrap();
        let ids = ["A", "B", "C"].map(|title| {
            let item = items::create(&database, MediaKind::Movie, title, None).unwrap();
            add(&database, &list.id, &item.id).unwrap();
            add(&database, &other.id, &item.id).unwrap();
            item.id
        });

        assert!(move_to_top(&database, &list.id, &ids[2]).unwrap());
        assert_eq!(titles(&database, &list.id), ["C", "A", "B"]);
        assert!(!move_to_top(&database, &list.id, &ids[2]).unwrap());
        assert!(move_to_bottom(&database, &list.id, &ids[0]).unwrap());
        assert_eq!(titles(&database, &list.id), ["C", "B", "A"]);
        assert!(!move_to_bottom(&database, &list.id, &ids[0]).unwrap());
        assert_eq!(titles(&database, &other.id), ["A", "B", "C"]);
    }

    #[test]
    fn the_first_item_cannot_move_up() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let first = items::create(&database, MediaKind::Movie, "A", None).unwrap();
        let second = items::create(&database, MediaKind::Book, "B", None).unwrap();
        add(&database, &list.id, &first.id).unwrap();
        add(&database, &list.id, &second.id).unwrap();

        assert!(!move_up(&database, &list.id, &first.id).unwrap());

        assert_eq!(titles(&database, &list.id), ["A", "B"]);
    }

    #[test]
    fn the_last_item_cannot_move_down() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let first = items::create(&database, MediaKind::Movie, "A", None).unwrap();
        let second = items::create(&database, MediaKind::Book, "B", None).unwrap();
        add(&database, &list.id, &first.id).unwrap();
        add(&database, &list.id, &second.id).unwrap();

        assert!(!move_down(&database, &list.id, &second.id).unwrap());

        assert_eq!(titles(&database, &list.id), ["A", "B"]);
    }

    #[test]
    fn moving_a_missing_item_reports_no_change() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let item = items::create(&database, MediaKind::Movie, "A", None).unwrap();
        add(&database, &list.id, &item.id).unwrap();

        assert!(!move_up(&database, &list.id, "missing").unwrap());
        assert!(!move_down(&database, &list.id, "missing").unwrap());

        assert_eq!(titles(&database, &list.id), ["A"]);
    }

    #[test]
    fn moving_an_item_only_affects_its_own_list() {
        let database = database();
        let first_list = lists::create(&database, "First").unwrap();
        let second_list = lists::create(&database, "Second").unwrap();
        let first = items::create(&database, MediaKind::Movie, "A", None).unwrap();
        let second = items::create(&database, MediaKind::Book, "B", None).unwrap();
        let other = items::create(&database, MediaKind::Game, "C", None).unwrap();
        add(&database, &first_list.id, &first.id).unwrap();
        add(&database, &first_list.id, &second.id).unwrap();
        add(&database, &second_list.id, &other.id).unwrap();

        assert!(!move_up(&database, &second_list.id, &other.id).unwrap());

        assert_eq!(titles(&database, &first_list.id), ["A", "B"]);
        assert_eq!(titles(&database, &second_list.id), ["C"]);
    }

    #[test]
    fn moving_after_a_removal_swaps_with_the_previous_neighbour() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let first = items::create(&database, MediaKind::Movie, "A", None).unwrap();
        let second = items::create(&database, MediaKind::Book, "B", None).unwrap();
        let third = items::create(&database, MediaKind::Game, "C", None).unwrap();
        add(&database, &list.id, &first.id).unwrap();
        add(&database, &list.id, &second.id).unwrap();
        add(&database, &list.id, &third.id).unwrap();
        remove(&database, &list.id, &second.id).unwrap();

        assert!(move_up(&database, &list.id, &third.id).unwrap());

        assert_eq!(titles(&database, &list.id), ["C", "A"]);
    }

    fn three_items(database: &Database) -> (lists::List, Vec<items::Item>) {
        let list = lists::create(database, "Queue").unwrap();
        let zebra = items::create(database, MediaKind::Movie, "Zebra", Some(2001)).unwrap();
        let apple = items::create(database, MediaKind::Book, "apple", Some(1999)).unwrap();
        let mango = items::create(database, MediaKind::Game, "Mango", None).unwrap();
        add(database, &list.id, &zebra.id).unwrap();
        add(database, &list.id, &apple.id).unwrap();
        add(database, &list.id, &mango.id).unwrap();

        let stored = all(database, &list.id).unwrap();
        (list, stored)
    }

    fn view_titles(items: &[&items::Item]) -> Vec<String> {
        items.iter().map(|item| item.title.clone()).collect()
    }

    #[test]
    fn every_sort_has_a_stable_key_and_a_label() {
        let keys: Vec<&str> = Sort::ALL.iter().map(|sort| sort.key()).collect();

        assert_eq!(keys, ["manual", "title", "year"]);
        assert!(Sort::ALL.iter().all(|sort| !sort.label().is_empty()));
    }

    #[test]
    fn manual_sort_keeps_the_position_order() {
        let database = database();
        let (_, stored) = three_items(&database);
        let mut view: Vec<&items::Item> = stored.iter().collect();

        sort_items(&mut view, Sort::Manual);

        assert_eq!(view_titles(&view), ["Zebra", "apple", "Mango"]);
    }

    #[test]
    fn title_sort_ignores_case() {
        let database = database();
        let (_, stored) = three_items(&database);
        let mut view: Vec<&items::Item> = stored.iter().collect();

        sort_items(&mut view, Sort::Title);

        assert_eq!(view_titles(&view), ["apple", "Mango", "Zebra"]);
    }

    #[test]
    fn year_sort_puts_unknown_years_last() {
        let database = database();
        let (_, stored) = three_items(&database);
        let mut view: Vec<&items::Item> = stored.iter().collect();

        sort_items(&mut view, Sort::Year);

        assert_eq!(view_titles(&view), ["apple", "Zebra", "Mango"]);
    }

    #[test]
    fn sorting_a_view_does_not_change_the_stored_positions() {
        let database = database();
        let (list, stored) = three_items(&database);
        let mut view: Vec<&items::Item> = stored.iter().collect();

        sort_items(&mut view, Sort::Title);

        let stored_titles: Vec<String> = all(&database, &list.id)
            .unwrap()
            .into_iter()
            .map(|item| item.title)
            .collect();
        assert_eq!(stored_titles, ["Zebra", "apple", "Mango"]);
    }

    #[test]
    fn sorting_keeps_the_manual_order_for_equal_years() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let first = items::create(&database, MediaKind::Movie, "First", Some(2001)).unwrap();
        let second = items::create(&database, MediaKind::Book, "Second", Some(2001)).unwrap();
        add(&database, &list.id, &first.id).unwrap();
        add(&database, &list.id, &second.id).unwrap();
        let stored = all(&database, &list.id).unwrap();
        let mut view: Vec<&items::Item> = stored.iter().collect();

        sort_items(&mut view, Sort::Year);

        assert_eq!(view_titles(&view), ["First", "Second"]);
    }

    #[test]
    fn a_fresh_database_has_no_memberships() {
        let database = database();

        assert_eq!(memberships(&database).unwrap(), Vec::<Membership>::new());
    }

    #[test]
    fn memberships_list_every_pair_with_its_position() {
        let database = database();
        let first_list = lists::create(&database, "First list").unwrap();
        let second_list = lists::create(&database, "Second list").unwrap();
        let first = items::create(&database, MediaKind::Movie, "First", None).unwrap();
        let second = items::create(&database, MediaKind::Book, "Second", None).unwrap();

        add(&database, &first_list.id, &first.id).unwrap();
        add(&database, &first_list.id, &second.id).unwrap();
        add(&database, &second_list.id, &second.id).unwrap();

        let stored = memberships(&database).unwrap();
        assert_eq!(stored.len(), 3);

        let first_list_items: Vec<&Membership> = stored
            .iter()
            .filter(|membership| membership.list_id == first_list.id)
            .collect();
        assert_eq!(first_list_items.len(), 2);
        assert_eq!(first_list_items[0].item_id, first.id);
        assert_eq!(first_list_items[0].position, 0);
        assert_eq!(first_list_items[1].item_id, second.id);
        assert_eq!(first_list_items[1].position, 1);

        let second_list_items: Vec<&Membership> = stored
            .iter()
            .filter(|membership| membership.list_id == second_list.id)
            .collect();
        assert_eq!(second_list_items.len(), 1);
        assert_eq!(second_list_items[0].item_id, second.id);
        assert_eq!(second_list_items[0].position, 0);
    }

    #[test]
    fn removing_a_membership_drops_only_that_pair() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let keep = items::create(&database, MediaKind::Game, "Keep", None).unwrap();
        let drop = items::create(&database, MediaKind::Show, "Drop", None).unwrap();
        add(&database, &list.id, &keep.id).unwrap();
        add(&database, &list.id, &drop.id).unwrap();

        remove(&database, &list.id, &drop.id).unwrap();

        let stored = memberships(&database).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].item_id, keep.id);
    }

    fn membership_count(database: &Database) -> i64 {
        database
            .connection()
            .query_row("SELECT COUNT(*) FROM list_items", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn adding_items_keeps_their_position_order() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let first = items::create(&database, MediaKind::Movie, "First", None).unwrap();
        let second = items::create(&database, MediaKind::Book, "Second", None).unwrap();

        assert!(add(&database, &list.id, &first.id).unwrap());
        assert!(add(&database, &list.id, &second.id).unwrap());

        let stored: Vec<String> = all(&database, &list.id)
            .unwrap()
            .into_iter()
            .map(|item| item.title)
            .collect();
        assert_eq!(stored, ["First", "Second"]);
    }

    #[test]
    fn adding_the_same_item_twice_does_not_duplicate_it() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let item = items::create(&database, MediaKind::Game, "Only once", None).unwrap();

        assert!(add(&database, &list.id, &item.id).unwrap());
        assert!(!add(&database, &list.id, &item.id).unwrap());

        assert_eq!(all(&database, &list.id).unwrap().len(), 1);
        assert_eq!(membership_count(&database), 1);
    }

    #[test]
    fn removing_an_item_keeps_the_rest() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let keep = items::create(&database, MediaKind::Show, "Keep", None).unwrap();
        let dropped = items::create(&database, MediaKind::Movie, "Remove", None).unwrap();
        add(&database, &list.id, &keep.id).unwrap();
        add(&database, &list.id, &dropped.id).unwrap();

        assert!(remove(&database, &list.id, &dropped.id).unwrap());

        assert_eq!(all(&database, &list.id).unwrap(), vec![keep]);
        assert!(!remove(&database, &list.id, &dropped.id).unwrap());
    }

    #[test]
    fn deleting_a_list_removes_its_memberships() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let item = items::create(&database, MediaKind::Movie, "Item", None).unwrap();
        add(&database, &list.id, &item.id).unwrap();

        assert!(lists::delete(&database, &list.id).unwrap());

        assert_eq!(membership_count(&database), 0);
        assert_eq!(items::all(&database).unwrap(), vec![item]);
    }

    #[test]
    fn deleting_an_item_removes_its_memberships() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let item = items::create(&database, MediaKind::Movie, "Item", None).unwrap();
        add(&database, &list.id, &item.id).unwrap();

        assert!(items::delete(&database, &item.id).unwrap());

        assert_eq!(membership_count(&database), 0);
        assert_eq!(lists::all(&database).unwrap(), vec![list]);
    }

    #[test]
    fn adding_a_missing_item_or_list_is_an_error() {
        let database = database();
        let list = lists::create(&database, "Queue").unwrap();
        let item = items::create(&database, MediaKind::Movie, "Item", None).unwrap();

        assert!(add(&database, "missing", &item.id).is_err());
        assert!(add(&database, &list.id, "missing").is_err());
        assert_eq!(membership_count(&database), 0);
    }
}
