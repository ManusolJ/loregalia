use std::collections::HashMap;

use loregalia_core::providers::Candidate;
use loregalia_core::{
    Database, Result as CoreResult, items, list_items, lists, seasons, statuses, tags,
};

use super::tags_view::TagTarget;

#[derive(Default)]
pub(super) struct Library {
    pub(super) lists: Vec<lists::List>,
    pub(super) items: Vec<items::Item>,
    index: HashMap<String, usize>,
    pub(super) statuses: Vec<statuses::Status>,
    pub(super) memberships: Vec<list_items::Membership>,
    pub(super) tags: Vec<tags::Tag>,
    pub(super) item_tags: Vec<tags::Tagging>,
    pub(super) list_tags: Vec<tags::Tagging>,
    pub(super) seasons: Vec<seasons::Season>,
}

pub(super) fn load(database: &Database) -> CoreResult<Library> {
    let items = items::all(database)?;
    let index = items
        .iter()
        .enumerate()
        .map(|(index, item)| (item.id.clone(), index))
        .collect();

    Ok(Library {
        lists: lists::all(database)?,
        items,
        index,
        statuses: statuses::all(database)?,
        memberships: list_items::memberships(database)?,
        tags: tags::all(database)?,
        item_tags: tags::item_taggings(database)?,
        list_tags: tags::list_taggings(database)?,
        seasons: seasons::all_for_every_show(database)?,
    })
}

impl Library {
    pub(super) fn replace(&mut self, item: items::Item) {
        if let Some(index) = self.index.get(&item.id)
            && let Some(slot) = self.items.get_mut(*index)
        {
            *slot = item;
        }
    }

    pub(super) fn item(&self, id: &str) -> Option<&items::Item> {
        self.items.get(*self.index.get(id)?)
    }

    pub(super) fn list_count(&self, list_id: &str) -> usize {
        self.memberships
            .iter()
            .filter(|membership| membership.list_id == list_id)
            .count()
    }

    pub(super) fn items_in_list(&self, list_id: &str) -> Vec<&items::Item> {
        self.memberships
            .iter()
            .filter(|membership| membership.list_id == list_id)
            .filter_map(|membership| self.item(&membership.item_id))
            .collect()
    }

    pub(super) fn holds(&self, list_id: &str, item_id: &str) -> bool {
        self.memberships
            .iter()
            .any(|membership| membership.list_id == list_id && membership.item_id == item_id)
    }

    pub(super) fn has_candidate(&self, candidate: &Candidate) -> bool {
        self.items.iter().any(|item| {
            item.source.as_deref() == Some(candidate.source.key())
                && item.external_id.as_deref() == Some(candidate.external_id.as_str())
        })
    }

    pub(super) fn seasons_for(&self, show_id: &str) -> Vec<&seasons::Season> {
        self.seasons
            .iter()
            .filter(|season| season.show_id == show_id)
            .collect()
    }

    pub(super) fn has_season(&self, show_id: &str, number: i32) -> bool {
        self.seasons
            .iter()
            .any(|season| season.show_id == show_id && season.season_number == number)
    }

    pub(super) fn status_of(&self, status_id: &str) -> Option<&statuses::Status> {
        self.statuses.iter().find(|status| status.id == status_id)
    }

    pub(super) fn tags_for<'a>(
        &'a self,
        links: &'a [tags::Tagging],
        owner_id: &str,
    ) -> Vec<&'a tags::Tag> {
        let mut attached: Vec<&tags::Tag> = links
            .iter()
            .filter(|link| link.owner_id == owner_id)
            .filter_map(|link| self.tags.iter().find(|tag| tag.id == link.tag_id))
            .collect();
        attached.sort_by(|left, right| left.name.cmp(&right.name));
        attached
    }

    pub(super) fn tag_name_taken(&self, id: &str, name: &str) -> bool {
        self.tags
            .iter()
            .any(|tag| tag.id != id && tag.name.eq_ignore_ascii_case(name))
    }

    pub(super) fn tag_is_attached(&self, target: &TagTarget, tag_id: &str) -> bool {
        match target {
            TagTarget::Item(id) => self
                .item_tags
                .iter()
                .any(|link| &link.owner_id == id && link.tag_id == tag_id),
            TagTarget::List(id) => self
                .list_tags
                .iter()
                .any(|link| &link.owner_id == id && link.tag_id == tag_id),
        }
    }
}
