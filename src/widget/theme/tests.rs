use crate::dom::{ShadowLayer, ShadowSpec};

use super::*;

#[test]
fn shadow_tokens_match_tdesign_official_values() {
    let light = UiTheme::light();
    let three = light.shadow(ShadowToken::Three);
    assert_eq!(three.layers().len(), 3);
    assert_eq!(
        *three.layers().first().expect("第一层存在"),
        ShadowLayer::new(0.0, 6.0, 30.0, 5.0, Color::new(0, 0, 0, 13))
    );

    let dark = UiTheme::dark();
    let one = dark.shadow(ShadowToken::One);
    assert_eq!(one.layers().len(), 3);
    assert_eq!(
        *one.layers().first().expect("第一层存在"),
        ShadowLayer::new(0.0, 4.0, 6.0, 0.0, Color::new(0, 0, 0, 15))
    );

    let custom = light
        .clone()
        .with_shadow(ShadowToken::Two, ShadowSpec::new(1.0, 2.0, 3.0, Color::BLACK));
    assert_eq!(custom.shadow(ShadowToken::Two).layers().len(), 1);
    assert_eq!(light.shadow(ShadowToken::Two).layers().len(), 3, "覆盖不污染原表");
}

#[test]
fn light_theme_exposes_tdesign_values_through_tokens() {
    let theme = UiTheme::light();
    assert_eq!(theme.mode(), ThemeMode::Light);
    assert!(!theme.is_dark());

    assert_eq!(
        theme.brand(Shade::Base),
        Color::new(0, 82, 217, 255),
        "brand-7 = #0052d9"
    );
    assert_eq!(theme.brand(Shade::Hover), Color::new(0x36, 0x6e, 0xf4, 255), "brand-6");
    assert_eq!(theme.brand(Shade::Active), Color::new(0, 0x3c, 0xab, 255), "brand-8");
    assert_eq!(
        theme.brand(Shade::Disabled),
        Color::new(0xb5, 0xc7, 0xff, 255),
        "brand-3"
    );
    assert_eq!(theme.brand(Shade::Light), Color::new(0xf2, 0xf3, 0xff, 255), "brand-1");
    assert_eq!(theme.gray(4), Color::new(0xdd, 0xdd, 0xdd, 255), "gray-4");
    assert_eq!(theme.bg(BgToken::Container), Color::WHITE);
    assert_eq!(theme.bg(BgToken::Component), theme.gray(3));
    assert_eq!(theme.text(TextToken::Primary).a, 230, "rgb(0,0,0,90%) ≈ 230");
    assert_eq!(theme.border(BorderToken::Level2), theme.gray(4));
    assert_eq!(theme.px(SizeToken::Comp(ControlHeight::M)), 32.0);
    assert_eq!(theme.radius(RadiusToken::Default), 3.0);
    assert_eq!(theme.font(FontToken::BodyMedium).size, 14.0);
    assert_eq!(theme.font(FontToken::TitleLarge).weight, 600);
}

#[test]
fn dark_theme_is_the_same_table_with_other_values() {
    let light = UiTheme::light();
    let dark = UiTheme::dark();
    assert!(dark.is_dark());
    assert_eq!(dark.mode(), ThemeMode::Dark);
    assert_eq!(
        dark.bg(BgToken::Container),
        Color::new(0x24, 0x24, 0x24, 255),
        "gray-13"
    );
    assert_eq!(dark.bg(BgToken::SpecialComponent), Color::TRANSPARENT);
    assert_eq!(dark.text(TextToken::Primary).r, 255);
    assert_ne!(dark.brand(Shade::Base), light.brand(Shade::Base), "深色主题品牌色更亮");

    // 同一批 token 名，两套值
    assert_eq!(light.tokens().len(), dark.tokens().len(), "两张表 token 集合一致");
    for (token, _) in light.tokens().iter() {
        assert!(dark.tokens().get(token).is_some(), "深色表缺少 {}", token.name());
    }
    // 尺寸 / 圆角 / 字体与主题无关
    assert_eq!(dark.px(SizeToken::Icon), light.px(SizeToken::Icon));
    assert_eq!(dark.radius(RadiusToken::Round), light.radius(RadiusToken::Round));
    assert_eq!(dark.font(FontToken::BodySmall), light.font(FontToken::BodySmall));
}

#[test]
fn every_token_has_a_tdesign_variable_name() {
    let theme = UiTheme::light();
    let mut names = Vec::new();
    for (token, _) in theme.tokens().iter() {
        let name = token.name();
        assert!(name.starts_with("--td-"), "token 名必须是 TDesign 变量：{name}");
        assert!(!name.contains("__"), "命名不该出现空段：{name}");
        names.push(name);
    }
    names.sort();
    let count = names.len();
    names.dedup();
    assert_eq!(names.len(), count, "token 名必须唯一");
    assert!(count > 60, "token 表规模过小，实得 {count}");
}

#[test]
fn functional_shades_follow_the_shared_derivation_rule() {
    let theme = UiTheme::light();
    // brand base=7、warning/success=5、error=6
    assert_eq!(theme.brand(Shade::Base), theme.color(ColorToken::Ramp(Ramp::Brand, 7)));
    assert_eq!(
        theme.warning(Shade::Base),
        theme.color(ColorToken::Ramp(Ramp::Warning, 5))
    );
    assert_eq!(theme.error(Shade::Base), theme.color(ColorToken::Ramp(Ramp::Error, 6)));
    assert_eq!(
        theme.success(Shade::Base),
        theme.color(ColorToken::Ramp(Ramp::Success, 5))
    );

    for family in [Family::Brand, Family::Warning, Family::Error, Family::Success] {
        let base = theme.functional(family, Shade::Base);
        assert_eq!(
            theme.functional(family, Shade::Focus),
            theme.color(ColorToken::Ramp(
                match family {
                    Family::Brand => Ramp::Brand,
                    Family::Warning => Ramp::Warning,
                    Family::Error => Ramp::Error,
                    Family::Success => Ramp::Success,
                },
                2
            ))
        );
        assert_ne!(base, theme.functional(family, Shade::Hover), "{family:?} hover 必须变");
        assert_ne!(
            base,
            theme.functional(family, Shade::Disabled),
            "{family:?} disabled 必须变"
        );
    }
}

#[test]
fn overrides_keep_every_other_token() {
    let custom = UiTheme::light().with_color(ColorToken::Bg(BgToken::Container), Color::new(1, 2, 3, 255));
    let light = UiTheme::light();
    assert_eq!(custom.bg(BgToken::Container), Color::new(1, 2, 3, 255));
    assert_eq!(
        custom.brand(Shade::Base),
        light.brand(Shade::Base),
        "其余 token 原样继承"
    );
    assert_eq!(custom.tokens().len(), light.tokens().len());

    let bigger = UiTheme::light().with_px(SizeToken::Comp(ControlHeight::M), 44.0);
    assert_eq!(bigger.px(SizeToken::Comp(ControlHeight::M)), 44.0);
}

#[test]
fn tone_palette_resolves_every_state_without_fallbacks() {
    let theme = UiTheme::light();
    let primary = theme.tone(ControlTone::Primary);
    assert_eq!(primary.fill, theme.brand(Shade::Base));
    assert_eq!(primary.fill_hover, theme.brand(Shade::Hover));
    assert_eq!(primary.light, theme.brand(Shade::Light));
    assert_eq!(primary.on_fill, theme.text(TextToken::Anti));

    let neutral = theme.tone(ControlTone::Default);
    assert_eq!(neutral.fill, theme.bg(BgToken::Component));
    assert_eq!(neutral.on_fill, theme.text(TextToken::Primary));
    assert_eq!(
        neutral.text_hover,
        theme.text(TextToken::Primary),
        "中性文字按钮 hover 不换字色"
    );
    assert_eq!(neutral.accent_hover, theme.brand(Shade::Hover));

    // 各功能色档都从 token 取到具体颜色，不与中性档撞色
    for tone in [
        ControlTone::Primary,
        ControlTone::Danger,
        ControlTone::Success,
        ControlTone::Warning,
    ] {
        let palette = theme.tone(tone);
        assert_ne!(palette.fill, Color::TRANSPARENT);
        assert_ne!(palette.fill, neutral.fill);
        assert_ne!(palette.accent_hover, palette.accent);
    }
}

#[test]
fn ramp_levels_are_clamped_in_names_and_lookups() {
    assert_eq!(
        ColorToken::Ramp(Ramp::Brand, 0).name(),
        "--td-brand-color-1",
        "0 夹到 1"
    );
    assert_eq!(ColorToken::Ramp(Ramp::Gray, 99).name(), "--td-gray-color-14");
    assert_eq!(
        ColorToken::Functional(Family::Error, Shade::Hover).name(),
        "--td-error-color-hover"
    );
    assert_eq!(SizeToken::Comp(ControlHeight::Xl).name(), "--td-comp-size-xl");
    assert_eq!(RadiusToken::ExtraLarge.name(), "--td-radius-extraLarge");
    assert_eq!(FontToken::HeadlineSmall.name(), "--td-font-headline-small");
}
