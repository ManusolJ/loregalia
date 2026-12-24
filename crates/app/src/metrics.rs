use gpui_kit::prelude::*;
use gpui_kit::{FontWeight, Pixels, px};

use crate::theme::DISPLAY_FONT;

pub const RADIUS_CONTROL: Pixels = px(6.0);
pub const RADIUS_CARD: Pixels = px(8.0);
pub const RADIUS_ROW: Pixels = px(10.0);
pub const CHIP_HEIGHT: Pixels = px(24.0);
pub const ICON_SMALL: Pixels = px(16.0);
pub const ICON: Pixels = px(20.0);

pub trait TypeScale: Styled + Sized {
    fn meta(self) -> Self {
        self.text_size(px(12.0)).line_height(px(16.0))
    }

    fn body(self) -> Self {
        self.text_size(px(14.0)).line_height(px(20.0))
    }

    fn reading(self) -> Self {
        self.text_size(px(16.0)).line_height(px(24.0))
    }

    fn section_title(self) -> Self {
        self.reading().font_weight(FontWeight::SEMIBOLD)
    }

    fn detail_title(self) -> Self {
        self.font_family(DISPLAY_FONT)
            .text_size(px(24.0))
            .line_height(px(28.0))
            .font_weight(FontWeight::SEMIBOLD)
    }

    fn page_title(self) -> Self {
        self.font_family(DISPLAY_FONT)
            .text_size(px(28.0))
            .line_height(px(34.0))
            .font_weight(FontWeight::SEMIBOLD)
    }
}

impl<T: Styled + Sized> TypeScale for T {}
