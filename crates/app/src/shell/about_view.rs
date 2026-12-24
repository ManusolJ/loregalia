use std::sync::{Arc, LazyLock};

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, Image, ImageFormat, ObjectFit, Role, TestSupportExt, div,
    img, px, rgb,
};
use loregalia_core::media::MediaKind;

use super::widgets::FORM_WIDTH;
use super::{Screen, Shell};
use crate::metrics::{ICON_SMALL, TypeScale};
use crate::startup::StorageState;
use crate::theme::Palette;

const SOURCE_COLUMN: f32 = 112.0;
const TMDB_LOGO_HEIGHT: f32 = 12.0;
const TMDB_LOGO_RATIO: f32 = 273.42 / 35.52;
const TMDB_NOTICE: &str = "This application uses TMDB and the TMDB APIs but is not endorsed, certified, or otherwise approved by TMDB";

const LICENSE_URL: &str = "https://github.com/ManusolJ/loregalia/blob/main/LICENSE";
const KOFI_URL: &str = "https://ko-fi.com/manusolj";
const KOFI_LABEL: &str = "Support Loregalia on Ko-fi";
const SUPPORT_NOTE: &str = "Loregalia is free, and every feature stays free. If it is useful to you, you can buy me a coffee.";

static TMDB_LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../../assets/tmdb-logo.svg").to_vec(),
    ))
});

pub(super) const PRIVACY_NOTES: [(IconName, &str); 3] = [
    (
        IconName::HardDrive,
        "Your library stays on this computer. There is no account, and nothing is uploaded.",
    ),
    (
        IconName::Globe,
        "TVmaze, Open Library, the cover servers and GitHub (for new versions) are asked \
         directly. They see your IP address.",
    ),
    (
        IconName::Server,
        "Movies and games go through the Loregalia server, which keeps nothing that identifies \
         you. Your own keys in Settings skip it.",
    ),
];

struct SourceRow {
    id: &'static str,
    kind: MediaKind,
    name: &'static str,
    link_id: &'static str,
    href: &'static str,
}

const SOURCES: [SourceRow; 4] = [
    SourceRow {
        id: "about-tvmaze",
        kind: MediaKind::Show,
        name: "TVmaze",
        link_id: "tvmaze-link",
        href: "https://www.tvmaze.com/api",
    },
    SourceRow {
        id: "about-tmdb",
        kind: MediaKind::Movie,
        name: "TMDB",
        link_id: "tmdb-link",
        href: "https://www.themoviedb.org/",
    },
    SourceRow {
        id: "about-openlibrary",
        kind: MediaKind::Book,
        name: "Open Library",
        link_id: "openlibrary-link",
        href: "https://openlibrary.org/",
    },
    SourceRow {
        id: "about-igdb",
        kind: MediaKind::Game,
        name: "IGDB",
        link_id: "igdb-link",
        href: "https://www.igdb.com/",
    },
];

impl Shell {
    pub(super) fn begin_about(&mut self, cx: &mut Context<Self>) {
        self.show(Screen::About);
        cx.notify();
    }

    fn source_row(source: &SourceRow, palette: &Palette) -> AnyElement {
        let extra = match source.kind {
            MediaKind::Show => Some(
                Self::web_link(
                    "cc-by-sa-link",
                    "CC BY-SA 4.0",
                    super::detail_view::TVMAZE_LICENSE,
                )
                .xsmall()
                .into_any_element(),
            ),
            MediaKind::Movie => Some(
                img(TMDB_LOGO.clone())
                    .h(px(TMDB_LOGO_HEIGHT))
                    .w(px(TMDB_LOGO_HEIGHT * TMDB_LOGO_RATIO))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
            ),
            MediaKind::Book | MediaKind::Game => None,
        };

        div()
            .id(source.id)
            .test_support()
            .aria_label(match source.kind {
                MediaKind::Movie => TMDB_NOTICE.to_string(),
                _ => format!("{} from {}", source.kind.plural_label(), source.name),
            })
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .w(px(SOURCE_COLUMN))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(rgb(palette.muted))
                    .child(
                        Icon::new(Self::media_kind_icon(source.kind))
                            .with_size(ICON_SMALL)
                            .text_color(rgb(palette.muted)),
                    )
                    .child(source.kind.plural_label()),
            )
            .child(
                div()
                    .id(source.link_id)
                    .test_support()
                    .font_weight(FontWeight::MEDIUM)
                    .child(Self::web_link(
                        format!("{}-anchor", source.link_id),
                        source.name,
                        source.href,
                    )),
            )
            .child(div().flex_1())
            .children(extra.map(|extra| div().meta().text_color(rgb(palette.muted)).child(extra)))
            .into_any_element()
    }

    pub(super) fn about_element(&self, palette: &Palette, cx: &Context<Self>) -> AnyElement {
        let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
        let data_path = match &self.storage {
            StorageState::Ready(path) => path.display().to_string(),
            StorageState::Failed(_) => String::new(),
        };

        let intro = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(Self::form_heading("About Loregalia"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(rgb(palette.muted))
                    .child(
                        div()
                            .id("about-version")
                            .test_support()
                            .aria_label(version.clone())
                            .child(version),
                    )
                    .child("·")
                    .child(Self::web_link("license-link", "MIT License", LICENSE_URL)),
            )
            .child(
                div()
                    .pt_2()
                    .reading()
                    .child("A local-first planner for what to watch, read and play next."),
            )
            .into_any_element();
        let notice = div()
            .id("tmdb-notice")
            .test_support()
            .aria_label(TMDB_NOTICE)
            .pt_1()
            .meta()
            .text_color(rgb(palette.muted))
            .child(format!("{TMDB_NOTICE}."));
        let sources = Self::card("about-sources", "Metadata sources", palette)
            .children(
                SOURCES
                    .iter()
                    .map(|source| Self::source_row(source, palette)),
            )
            .child(notice)
            .into_any_element();
        let privacy = Self::card("about-privacy", "Privacy", palette)
            .children(
                PRIVACY_NOTES
                    .iter()
                    .map(|(icon, note)| Self::noted(*icon, div().child(*note), palette)),
            )
            .into_any_element();
        let kofi = div()
            .id("kofi-link")
            .test_support()
            .aria_label(KOFI_LABEL)
            .font_weight(FontWeight::MEDIUM)
            .flex()
            .child(Self::web_link("kofi-anchor", KOFI_LABEL, KOFI_URL));
        let support = Self::card("about-support", "Support", palette)
            .child(Self::noted(
                IconName::Heart,
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(SUPPORT_NOTE)
                    .child(kofi),
                palette,
            ))
            .into_any_element();
        let data = div()
            .id("about-data")
            .test_support()
            .aria_label(format!("Data file: {data_path}"))
            .meta()
            .text_color(rgb(palette.muted))
            .child(format!("Data file: {data_path}"))
            .into_any_element();

        self.page
            .column(vec![intro, sources, privacy, support, data], cx)
            .gap_6()
            .id("about-screen")
            .role(Role::Region)
            .test_support()
            .aria_label("About Loregalia")
            .w_full()
            .max_w(px(FORM_WIDTH))
            .into_any_element()
    }

    fn noted(icon: IconName, content: Div, palette: &Palette) -> AnyElement {
        div()
            .flex()
            .items_start()
            .gap_3()
            .child(
                div().pt_0p5().child(
                    Icon::new(icon)
                        .with_size(ICON_SMALL)
                        .text_color(rgb(palette.accent)),
                ),
            )
            .child(content.flex_1().min_w_0())
            .into_any_element()
    }
}
