//! 深色主题的 TDesign token 表（与 `light.rs` 是同一套 token 的另一组值）。

use crate::dom::{ShadowLayer, ShadowSpec};
use crate::geom::Color;

use super::palette::*;
use super::{BgToken, BorderToken, Family, MiscToken, Ramp, ShadowToken, TextToken, Tokens};

pub(super) fn tokens() -> Tokens {
    Builder::new()
        .ramp(Ramp::Brand, &BRAND_DARK)
        .ramp(Ramp::Warning, &WARNING_DARK)
        .ramp(Ramp::Error, &ERROR_DARK)
        .ramp(Ramp::Success, &SUCCESS_DARK)
        .ramp(Ramp::Gray, &GRAY)
        .functional(Family::Brand, &BRAND_DARK)
        .functional(Family::Warning, &WARNING_DARK)
        .functional(Family::Error, &ERROR_DARK)
        .functional(Family::Success, &SUCCESS_DARK)
        .bg(BgToken::Page, GRAY[13])
        .bg(BgToken::Container, GRAY[12])
        .bg(BgToken::ContainerHover, GRAY[11])
        .bg(BgToken::ContainerActive, GRAY[9])
        .bg(BgToken::SecondaryContainer, GRAY[11])
        .bg(BgToken::Component, GRAY[10])
        .bg(BgToken::ComponentHover, GRAY[9])
        .bg(BgToken::ComponentActive, GRAY[8])
        .bg(BgToken::SecondaryComponent, GRAY[9])
        .bg(BgToken::ComponentDisabled, GRAY[11])
        .bg(BgToken::SpecialComponent, Color::TRANSPARENT)
        .text(TextToken::Primary, Color::new(255, 255, 255, 230))
        .text(TextToken::Secondary, Color::new(255, 255, 255, 140))
        .text(TextToken::Placeholder, Color::new(255, 255, 255, 89))
        .text(TextToken::Disabled, Color::new(255, 255, 255, 56))
        .text(TextToken::Anti, rgb(0xff, 0xff, 0xff))
        .text(TextToken::Brand, BRAND_DARK[7])
        .text(TextToken::Link, BRAND_DARK[7])
        .border(BorderToken::Level1, GRAY[10])
        .border(BorderToken::Level2, GRAY[8])
        .border(BorderToken::Stroke, GRAY[10])
        .border(BorderToken::Component, GRAY[8])
        .misc(MiscToken::MaskActive, Color::new(0, 0, 0, 153))
        .misc(MiscToken::MaskDisabled, Color::new(255, 255, 255, 153))
        .misc(MiscToken::Scrollbar, Color::new(255, 255, 255, 26))
        .misc(MiscToken::ScrollbarHover, Color::new(255, 255, 255, 77))
        .misc(MiscToken::ScrollTrack, rgb(0x33, 0x33, 0x33))
        .shadow(
            ShadowToken::One,
            ShadowSpec::from_layers(&[
                ShadowLayer::new(0.0, 4.0, 6.0, 0.0, Color::new(0, 0, 0, 15)),
                ShadowLayer::new(0.0, 1.0, 10.0, 0.0, Color::new(0, 0, 0, 20)),
                ShadowLayer::new(0.0, 2.0, 4.0, 0.0, Color::new(0, 0, 0, 31)),
            ]),
        )
        .shadow(
            ShadowToken::Two,
            ShadowSpec::from_layers(&[
                ShadowLayer::new(0.0, 8.0, 10.0, 0.0, Color::new(0, 0, 0, 31)),
                ShadowLayer::new(0.0, 3.0, 14.0, 0.0, Color::new(0, 0, 0, 26)),
                ShadowLayer::new(0.0, 5.0, 5.0, 0.0, Color::new(0, 0, 0, 41)),
            ]),
        )
        .shadow(
            ShadowToken::Three,
            ShadowSpec::from_layers(&[
                ShadowLayer::new(0.0, 16.0, 24.0, 0.0, Color::new(0, 0, 0, 36)),
                ShadowLayer::new(0.0, 6.0, 30.0, 0.0, Color::new(0, 0, 0, 31)),
                ShadowLayer::new(0.0, 8.0, 10.0, 0.0, Color::new(0, 0, 0, 51)),
            ]),
        )
        .scales()
        .build()
}
