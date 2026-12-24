use super::items_view::ItemEditor;
use super::lists_view::{AddPicker, Editor};
use super::restore_view::PendingRestore;
use super::seasons_view::SeasonEditor;
use super::tags_view::{TagEditor, TagRename};

pub(super) enum Form {
    List(Editor),
    DeleteList(String),
    Item(Box<ItemEditor>),
    DeleteItem { id: String, behind: Option<String> },
    Restore(PendingRestore),
}

impl Form {
    pub(super) fn asks(&self) -> bool {
        match self {
            Self::DeleteList(_) | Self::DeleteItem { .. } | Self::Restore(_) => true,
            Self::List(_) | Self::Item(_) => false,
        }
    }
}

#[derive(Default)]
pub(super) struct Panels {
    pub(super) add_items: Option<AddPicker>,
    pub(super) lists_of: Option<String>,
    pub(super) tags: Option<TagEditor>,
    pub(super) rename_tag: Option<TagRename>,
    pub(super) delete_tag: Option<String>,
    pub(super) add_season: Option<SeasonEditor>,
    pub(super) season_status: Option<String>,
    pub(super) delete_season: Option<String>,
    pub(super) remove_keys: bool,
}

impl Panels {
    pub(super) fn is_open(&self) -> bool {
        let Self {
            add_items,
            lists_of,
            tags,
            rename_tag,
            delete_tag,
            add_season,
            season_status,
            delete_season,
            remove_keys,
        } = self;

        add_items.is_some()
            || lists_of.is_some()
            || tags.is_some()
            || rename_tag.is_some()
            || delete_tag.is_some()
            || add_season.is_some()
            || season_status.is_some()
            || delete_season.is_some()
            || *remove_keys
    }

    pub(super) fn asks(&self) -> bool {
        self.remove_keys || self.delete_season.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::Panels;

    #[test]
    fn any_open_panel_counts_as_open() {
        assert!(!Panels::default().is_open());
        assert!(
            Panels {
                season_status: Some("season".to_owned()),
                ..Panels::default()
            }
            .is_open()
        );
        assert!(
            Panels {
                remove_keys: true,
                ..Panels::default()
            }
            .asks()
        );
    }
}
