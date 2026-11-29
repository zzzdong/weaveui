//! 调色板与建表器：TDesign 明暗两套色阶 → [`Tokens`]。
//!
//! 取值逐条对应 `tdesign-common` 的 less 变量；控件不读这里，只读建好的 token 表。

use super::*;

use crate::dom::ShadowSpec;
use crate::geom::Color;

pub(super) const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r, g, b, 255)
}

pub(super) const BRAND_LIGHT: [Color; 10] = [
    rgb(0xf2, 0xf3, 0xff),
    rgb(0xd9, 0xe1, 0xff),
    rgb(0xb5, 0xc7, 0xff),
    rgb(0x8e, 0xab, 0xff),
    rgb(0x61, 0x8d, 0xff),
    rgb(0x36, 0x6e, 0xf4),
    rgb(0x00, 0x52, 0xd9),
    rgb(0x00, 0x3c, 0xab),
    rgb(0x00, 0x2a, 0x7c),
    rgb(0x00, 0x1a, 0x57),
];

pub(super) const BRAND_DARK: [Color; 10] = [
    rgb(0x1b, 0x2f, 0x51),
    rgb(0x17, 0x34, 0x63),
    rgb(0x14, 0x39, 0x75),
    rgb(0x10, 0x3d, 0x88),
    rgb(0x0d, 0x42, 0x9a),
    rgb(0x05, 0x4b, 0xbe),
    rgb(0x26, 0x67, 0xd4),
    rgb(0x45, 0x82, 0xe6),
    rgb(0x69, 0x9e, 0xf5),
    rgb(0x96, 0xbb, 0xf8),
];

pub(super) const WARNING_LIGHT: [Color; 10] = [
    rgb(0xff, 0xf1, 0xe9),
    rgb(0xff, 0xd9, 0xc2),
    rgb(0xff, 0xb9, 0x8c),
    rgb(0xfa, 0x95, 0x50),
    rgb(0xe3, 0x73, 0x18),
    rgb(0xbe, 0x5a, 0x00),
    rgb(0x95, 0x45, 0x00),
    rgb(0x71, 0x33, 0x00),
    rgb(0x53, 0x23, 0x00),
    rgb(0x3b, 0x17, 0x00),
];

pub(super) const WARNING_DARK: [Color; 10] = [
    rgb(0x4f, 0x2a, 0x1d),
    rgb(0x58, 0x2f, 0x21),
    rgb(0x73, 0x3c, 0x23),
    rgb(0xa7, 0x5d, 0x2b),
    rgb(0xcf, 0x6e, 0x2d),
    rgb(0xdc, 0x76, 0x33),
    rgb(0xe8, 0x93, 0x5c),
    rgb(0xec, 0xbf, 0x91),
    rgb(0xee, 0xd7, 0xbf),
    rgb(0xf3, 0xe9, 0xdc),
];

pub(super) const ERROR_LIGHT: [Color; 10] = [
    rgb(0xff, 0xf0, 0xed),
    rgb(0xff, 0xd8, 0xd2),
    rgb(0xff, 0xb9, 0xb0),
    rgb(0xff, 0x92, 0x85),
    rgb(0xf6, 0x68, 0x5d),
    rgb(0xd5, 0x49, 0x41),
    rgb(0xad, 0x35, 0x2f),
    rgb(0x88, 0x1f, 0x1c),
    rgb(0x68, 0x07, 0x0a),
    rgb(0x49, 0x00, 0x02),
];

pub(super) const ERROR_DARK: [Color; 10] = [
    rgb(0x47, 0x23, 0x24),
    rgb(0x5e, 0x2a, 0x2d),
    rgb(0x70, 0x34, 0x39),
    rgb(0x83, 0x38, 0x3e),
    rgb(0xa0, 0x3f, 0x46),
    rgb(0xc6, 0x47, 0x51),
    rgb(0xde, 0x66, 0x70),
    rgb(0xec, 0x88, 0x8e),
    rgb(0xed, 0xb1, 0xb6),
    rgb(0xee, 0xce, 0xd0),
];

pub(super) const SUCCESS_LIGHT: [Color; 10] = [
    rgb(0xe3, 0xf9, 0xe9),
    rgb(0xc6, 0xf3, 0xd7),
    rgb(0x92, 0xda, 0xb2),
    rgb(0x56, 0xc0, 0x8d),
    rgb(0x2b, 0xa4, 0x71),
    rgb(0x00, 0x88, 0x58),
    rgb(0x00, 0x6c, 0x45),
    rgb(0x00, 0x53, 0x34),
    rgb(0x00, 0x3b, 0x23),
    rgb(0x00, 0x25, 0x15),
];

pub(super) const SUCCESS_DARK: [Color; 10] = [
    rgb(0x19, 0x3a, 0x2a),
    rgb(0x1a, 0x42, 0x30),
    rgb(0x17, 0x53, 0x3d),
    rgb(0x0d, 0x7a, 0x55),
    rgb(0x05, 0x94, 0x65),
    rgb(0x43, 0xaf, 0x8a),
    rgb(0x46, 0xbf, 0x96),
    rgb(0x80, 0xd2, 0xb6),
    rgb(0xb4, 0xe1, 0xd3),
    rgb(0xde, 0xed, 0xe8),
];

/// 灰阶在深浅主题间共用（TDesign 原样如此）。
pub(super) const GRAY: [Color; 14] = [
    rgb(0xf3, 0xf3, 0xf3),
    rgb(0xee, 0xee, 0xee),
    rgb(0xe8, 0xe8, 0xe8),
    rgb(0xdd, 0xdd, 0xdd),
    rgb(0xc6, 0xc6, 0xc6),
    rgb(0xa6, 0xa6, 0xa6),
    rgb(0x8b, 0x8b, 0x8b),
    rgb(0x77, 0x77, 0x77),
    rgb(0x5e, 0x5e, 0x5e),
    rgb(0x4b, 0x4b, 0x4b),
    rgb(0x39, 0x39, 0x39),
    rgb(0x2c, 0x2c, 0x2c),
    rgb(0x24, 0x24, 0x24),
    rgb(0x18, 0x18, 0x18),
];

/// 各功能色的基准级（TDesign：brand 7、warning 5、error 6、success 5）。
///
/// 用穷尽 `match` 表达：新增一个 `Family` 变体时编译直接失败，而不是悄悄套用某个
/// "默认基准级"（此前是 `find(..).map_or(7, ..)`，等于藏了第二份默认规则）。
pub(super) const fn base_level(family: Family) -> u8 {
    match family {
        Family::Brand => 7,
        Family::Warning => 5,
        Family::Error => 6,
        Family::Success => 5,
    }
}

/// 建表器：把"色阶 + 语义值"铺成 token 表。
pub(super) struct Builder {
    tokens: Tokens,
}

impl Builder {
    pub(super) fn new() -> Self {
        Self { tokens: Tokens::new() }
    }

    /// 插入一整套色阶（1..=levels）。
    pub(super) fn ramp(mut self, ramp: Ramp, steps: &[Color]) -> Self {
        for (index, color) in steps.iter().enumerate() {
            let level = (index + 1) as u8;
            self.tokens
                .insert(Token::Color(ColorToken::Ramp(ramp, level)), TokenValue::Color(*color));
        }
        self
    }

    /// 按 TDesign 的派生规则插入一族功能色（base 由 [`base_level`] 决定）。
    pub(super) fn functional(mut self, family: Family, steps: &[Color]) -> Self {
        let base = base_level(family);
        let at = |level: u8| -> Color {
            let index = usize::from(level.clamp(1, steps.len() as u8)) - 1;
            steps[index]
        };
        let shades = [
            (Shade::Base, base),
            (Shade::Hover, base - 1),
            (Shade::Focus, 2),
            (Shade::Active, base + 1),
            (Shade::Disabled, 3),
            (Shade::Light, 1),
            (Shade::LightHover, 2),
        ];
        for (shade, level) in shades {
            self.tokens.insert(
                Token::Color(ColorToken::Functional(family, shade)),
                TokenValue::Color(at(level)),
            );
        }
        self
    }

    pub(super) fn color(mut self, token: ColorToken, color: Color) -> Self {
        self.tokens.insert(Token::Color(token), TokenValue::Color(color));
        self
    }

    pub(super) fn bg(self, token: BgToken, color: Color) -> Self {
        self.color(ColorToken::Bg(token), color)
    }

    pub(super) fn text(self, token: TextToken, color: Color) -> Self {
        self.color(ColorToken::Text(token), color)
    }

    pub(super) fn border(self, token: BorderToken, color: Color) -> Self {
        self.color(ColorToken::Border(token), color)
    }

    pub(super) fn misc(self, token: MiscToken, color: Color) -> Self {
        self.color(ColorToken::Misc(token), color)
    }

    pub(super) fn shadow(mut self, token: ShadowToken, spec: ShadowSpec) -> Self {
        self.tokens.insert(Token::Shadow(token), TokenValue::Shadow(spec));
        self
    }

    /// 铺满全部尺寸 / 圆角 / 字体 token（这两组在深浅主题间一致）。
    pub(super) fn scales(mut self) -> Self {
        let heights = [
            ControlHeight::Xxxs,
            ControlHeight::Xxs,
            ControlHeight::Xs,
            ControlHeight::S,
            ControlHeight::M,
            ControlHeight::L,
            ControlHeight::Xl,
            ControlHeight::Xxl,
        ];
        for height in heights {
            self.tokens
                .insert(Token::Size(SizeToken::Comp(height)), TokenValue::Px(height.value()));
        }
        let paddings_lr = [
            PaddingLr::Xxs,
            PaddingLr::Xs,
            PaddingLr::S,
            PaddingLr::M,
            PaddingLr::L,
            PaddingLr::Xl,
            PaddingLr::Xxl,
        ];
        for padding in paddings_lr {
            self.tokens.insert(
                Token::Size(SizeToken::PaddingLr(padding)),
                TokenValue::Px(padding.value()),
            );
        }
        for padding in [PaddingTb::Xxs, PaddingTb::Xs, PaddingTb::S] {
            self.tokens.insert(
                Token::Size(SizeToken::PaddingTb(padding)),
                TokenValue::Px(padding.value()),
            );
        }
        for token in [
            SizeToken::Spacer,
            SizeToken::SpacerHalf,
            SizeToken::SpacerDouble,
            SizeToken::Icon,
        ] {
            self.tokens.insert(Token::Size(token), TokenValue::Px(token.value()));
        }
        for token in [
            RadiusToken::Small,
            RadiusToken::Default,
            RadiusToken::Medium,
            RadiusToken::Large,
            RadiusToken::ExtraLarge,
            RadiusToken::Round,
        ] {
            self.tokens.insert(Token::Radius(token), TokenValue::Px(token.value()));
        }
        for token in [
            FontToken::BodySmall,
            FontToken::BodyMedium,
            FontToken::BodyLarge,
            FontToken::TitleSmall,
            FontToken::TitleMedium,
            FontToken::TitleLarge,
            FontToken::HeadlineSmall,
            FontToken::HeadlineMedium,
        ] {
            self.tokens.insert(Token::Font(token), TokenValue::Text(token.value()));
        }
        self
    }

    pub(super) fn build(self) -> Tokens {
        self.tokens
    }
}
