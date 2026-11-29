//! 浅色主题的 TDesign token 表（与 `dark.rs` 是同一套 token 的另一组值）。

use crate::dom::{ShadowLayer, ShadowSpec};
use crate::geom::Color;

use super::palette::*;
use super::{BgToken, BorderToken, Family, MiscToken, Ramp, ShadowToken, TextToken, Tokens};

pub(super) fn tokens() -> Tokens {
    Builder::new()
        .ramp(Ramp::Brand, &BRAND_LIGHT)
        .ramp(Ramp::Warning, &WARNING_LIGHT)
        .ramp(Ramp::Error, &ERROR_LIGHT)
        .ramp(Ramp::Success, &SUCCESS_LIGHT)
        .ramp(Ramp::Gray, &GRAY)
        .functional(Family::Brand, &BRAND_LIGHT)
        .functional(Family::Warning, &WARNING_LIGHT)
        .functional(Family::Error, &ERROR_LIGHT)
        .functional(Family::Success, &SUCCESS_LIGHT)
        .bg(BgToken::Page, GRAY[1])
        .bg(BgToken::Container, rgb(0xff, 0xff, 0xff))
        .bg(BgToken::ContainerHover, GRAY[0])
        .bg(BgToken::ContainerActive, GRAY[2])
        .bg(BgToken::SecondaryContainer, GRAY[0])
        .bg(BgToken::Component, GRAY[2])
        .bg(BgToken::ComponentHover, GRAY[3])
        .bg(BgToken::ComponentActive, GRAY[5])
        .bg(BgToken::SecondaryComponent, GRAY[3])
        .bg(BgToken::ComponentDisabled, GRAY[1])
        .bg(BgToken::SpecialComponent, rgb(0xff, 0xff, 0xff))
        .text(TextToken::Primary, Color::new(0, 0, 0, 230))
        .text(TextToken::Secondary, Color::new(0, 0, 0, 153))
        .text(TextToken::Placeholder, Color::new(0, 0, 0, 102))
        .text(TextToken::Disabled, Color::new(0, 0, 0, 66))
        .text(TextToken::Anti, rgb(0xff, 0xff, 0xff))
        .text(TextToken::Brand, BRAND_LIGHT[6])
        .text(TextToken::Link, BRAND_LIGHT[7])
        .border(BorderToken::Level1, GRAY[2])
        .border(BorderToken::Level2, GRAY[3])
        .border(BorderToken::Stroke, GRAY[2])
        .border(BorderToken::Component, GRAY[3])
        .misc(MiscToken::MaskActive, Color::new(0, 0, 0, 153))
        .misc(MiscToken::MaskDisabled, Color::new(255, 255, 255, 153))
        .misc(MiscToken::Scrollbar, Color::new(0, 0, 0, 26))
        .misc(MiscToken::ScrollbarHover, Color::new(0, 0, 0, 77))
        .misc(MiscToken::ScrollTrack, rgb(0xff, 0xff, 0xff))
        .shadow(
            ShadowToken::One,
            ShadowSpec::from_layers(&[
                ShadowLayer::new(0.0, 1.0, 10.0, 0.0, Color::new(0, 0, 0, 13)),
                ShadowLayer::new(0.0, 4.0, 5.0, 0.0, Color::new(0, 0, 0, 20)),
                ShadowLayer::new(0.0, 2.0, 4.0, -1.0, Color::new(0, 0, 0, 31)),
            ]),
        )
        .shadow(
            ShadowToken::Two,
            ShadowSpec::from_layers(&[
                ShadowLayer::new(0.0, 3.0, 14.0, 2.0, Color::new(0, 0, 0, 13)),
                ShadowLayer::new(0.0, 8.0, 10.0, 1.0, Color::new(0, 0, 0, 15)),
                ShadowLayer::new(0.0, 5.0, 5.0, -3.0, Color::new(0, 0, 0, 26)),
            ]),
        )
        .shadow(
            ShadowToken::Three,
            ShadowSpec::from_layers(&[
                ShadowLayer::new(0.0, 6.0, 30.0, 5.0, Color::new(0, 0, 0, 13)),
                ShadowLayer::new(0.0, 16.0, 24.0, 2.0, Color::new(0, 0, 0, 10)),
                ShadowLayer::new(0.0, 8.0, 10.0, -5.0, Color::new(0, 0, 0, 20)),
            ]),
        )
        .scales()
        .build()
}
