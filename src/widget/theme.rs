//! 主题：**TDesign 设计 token 系统**。
//!
//! 这里不是"把颜色摊平成字段"，而是一张 **token 表**：
//!
//! - 每个 token 有稳定标识（[`Token`]）与 TDesign 变量名（[`Token::name`]，如
//!   `--td-brand-color-7`），可枚举、可打印、可按名覆盖；
//! - 浅色 / 深色只是**同一张表的两个实例**（[`UiTheme::light`] / [`UiTheme::dark`]），
//!   控件不认识"浅色""深色"，只按 token 取值；
//! - 自定义主题 = 从任意主题出发覆盖个别 token（[`UiTheme::with_color`] 等），
//!   其余 token 原样继承，不需要重建整套配色。
//!
//! 取值来源为 `tdesign-common`（`style/web/theme/_light.less`、`_dark.less`、
//! `_font.less`、`_radius.less`、`--td-size-*` 与各组件 `_var.less`），
//! token 名与 CSS 变量逐条对应，方便对照：
//!
//! ```text
//! --td-brand-color-7        → ColorToken::Ramp(Ramp::Brand, 7)
//! --td-brand-color-hover    → ColorToken::Functional(Family::Brand, Shade::Hover)
//! --td-bg-color-container   → ColorToken::Bg(BgToken::Container)
//! --td-comp-size-m          → SizeToken::CompM
//! --td-radius-default       → RadiusToken::Default
//! --td-font-body-medium     → FontToken::BodyMedium
//!```

mod dark;
mod light;
mod palette;
mod token;

pub use token::*;

use crate::dom::ShadowSpec;
use crate::geom::Color;

/// 一套主题：模式 + token 表。
///
/// 控件只按 token 取值，不认识"浅色/深色"；换主题就是换一张表。
#[derive(Debug, Clone, PartialEq)]
pub struct UiTheme {
    mode: ThemeMode,
    tokens: Tokens,
}

impl Default for UiTheme {
    fn default() -> Self {
        Self::light()
    }
}

impl UiTheme {
    /// 浅色主题（TDesign `theme-mode="light"`）。
    #[must_use]
    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            tokens: light::tokens(),
        }
    }

    /// 深色主题（TDesign `theme-mode="dark"`）。
    #[must_use]
    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            tokens: dark::tokens(),
        }
    }

    /// 主题模式。
    #[must_use]
    pub fn mode(&self) -> ThemeMode {
        self.mode
    }

    /// 是否深色。
    #[must_use]
    pub fn is_dark(&self) -> bool {
        self.mode == ThemeMode::Dark
    }

    /// token 表（内省 / 快照用）。
    #[must_use]
    pub fn tokens(&self) -> &Tokens {
        &self.tokens
    }

    /// 按任意 token 取值；缺失时返回 `None`（自定义主题可以只覆盖一部分）。
    #[must_use]
    pub fn token(&self, token: Token) -> Option<TokenValue> {
        self.tokens.get(token)
    }

    /// 取颜色 token。
    ///
    /// # Panics
    /// token 未定义或类型不对时 panic——内置主题的 token 表是完整的，
    /// 缺 token 属于装配错误，静默回退成透明色只会让 bug 更难找。
    #[must_use]
    pub fn color(&self, token: ColorToken) -> Color {
        match self.tokens.get(Token::Color(token)) {
            Some(TokenValue::Color(color)) => color,
            _ => panic!("主题缺少颜色 token {}", token.name()),
        }
    }

    /// 功能色：`theme.brand(Shade::Base)` / `theme.error(Shade::Hover)`。
    #[must_use]
    pub fn brand(&self, shade: Shade) -> Color {
        self.functional(Family::Brand, shade)
    }

    /// 警告色。
    #[must_use]
    pub fn warning(&self, shade: Shade) -> Color {
        self.functional(Family::Warning, shade)
    }

    /// 错误 / 危险色。
    #[must_use]
    pub fn error(&self, shade: Shade) -> Color {
        self.functional(Family::Error, shade)
    }

    /// 成功色。
    #[must_use]
    pub fn success(&self, shade: Shade) -> Color {
        self.functional(Family::Success, shade)
    }

    /// 任意功能色族。
    #[must_use]
    pub fn functional(&self, family: Family, shade: Shade) -> Color {
        self.color(ColorToken::Functional(family, shade))
    }

    /// 原色阶：`theme.gray(4)` / `theme.color(ColorToken::Ramp(Ramp::Brand, 2))`。
    #[must_use]
    pub fn gray(&self, level: u8) -> Color {
        self.color(ColorToken::Ramp(Ramp::Gray, level))
    }

    /// 背景色。
    #[must_use]
    pub fn bg(&self, token: BgToken) -> Color {
        self.color(ColorToken::Bg(token))
    }

    /// 文字色。
    #[must_use]
    pub fn text(&self, token: TextToken) -> Color {
        self.color(ColorToken::Text(token))
    }

    /// 边框色。
    #[must_use]
    pub fn border(&self, token: BorderToken) -> Color {
        self.color(ColorToken::Border(token))
    }

    /// 其它颜色（遮罩 / 滚动条）。
    #[must_use]
    pub fn misc(&self, token: MiscToken) -> Color {
        self.color(ColorToken::Misc(token))
    }

    /// 阴影 token（最多三层）。
    ///
    /// # Panics
    /// token 缺失或类型不对时 panic（与 [`UiTheme::color`] 同理）。
    #[must_use]
    pub fn shadow(&self, token: ShadowToken) -> ShadowSpec {
        match self.tokens.get(Token::Shadow(token)) {
            Some(TokenValue::Shadow(value)) => value,
            _ => panic!("主题缺少阴影 token {}", token.name()),
        }
    }

    /// 尺寸 token。
    ///
    /// # Panics
    /// token 缺失或类型不对时 panic（与 [`UiTheme::color`] 同理）。
    #[must_use]
    pub fn px(&self, token: SizeToken) -> f64 {
        match self.tokens.get(Token::Size(token)) {
            Some(TokenValue::Px(value)) => value,
            _ => panic!("主题缺少尺寸 token {}", token.name()),
        }
    }

    /// 圆角 token。
    #[must_use]
    pub fn radius(&self, token: RadiusToken) -> f64 {
        match self.tokens.get(Token::Radius(token)) {
            Some(TokenValue::Px(value)) => value,
            _ => panic!("主题缺少圆角 token {}", token.name()),
        }
    }

    /// 字体 token。
    #[must_use]
    pub fn font(&self, token: FontToken) -> TextStyle {
        match self.tokens.get(Token::Font(token)) {
            Some(TokenValue::Text(value)) => value,
            _ => panic!("主题缺少字体 token {}", token.name()),
        }
    }

    /// 解析一个控件配色档位（组件层 token：语义 token → 控件状态色）。
    ///
    /// 功能色档按 `(family, shade)` 派生；中性档从背景 / 边框 / 正文语义 token 取齐。
    /// 差异只在这一个函数里，控件拿到的是全部字段都已定值的 [`ToneColors`]。
    #[must_use]
    pub fn tone(&self, tone: ControlTone) -> ToneColors {
        let family = match tone {
            ControlTone::Primary => Family::Brand,
            ControlTone::Danger => Family::Error,
            ControlTone::Success => Family::Success,
            ControlTone::Warning => Family::Warning,
            ControlTone::Default => {
                return ToneColors {
                    fill: self.bg(BgToken::Component),
                    fill_hover: self.bg(BgToken::ComponentHover),
                    fill_active: self.bg(BgToken::ComponentActive),
                    fill_disabled: self.bg(BgToken::ComponentDisabled),
                    on_fill: self.text(TextToken::Primary),
                    accent: self.border(BorderToken::Level2),
                    accent_hover: self.brand(Shade::Hover),
                    accent_active: self.brand(Shade::Active),
                    light: self.bg(BgToken::SecondaryContainer),
                    on_light: self.text(TextToken::Primary),
                    outline: self.border(BorderToken::Component),
                    text: self.text(TextToken::Primary),
                    text_hover: self.text(TextToken::Primary),
                    text_active: self.text(TextToken::Primary),
                };
            }
        };
        ToneColors {
            fill: self.functional(family, Shade::Base),
            fill_hover: self.functional(family, Shade::Hover),
            fill_active: self.functional(family, Shade::Active),
            fill_disabled: self.functional(family, Shade::Disabled),
            on_fill: self.text(TextToken::Anti),
            accent: self.functional(family, Shade::Base),
            accent_hover: self.functional(family, Shade::Hover),
            accent_active: self.functional(family, Shade::Active),
            light: self.functional(family, Shade::Light),
            on_light: self.functional(family, Shade::Base),
            outline: self.functional(family, Shade::Base),
            text: self.functional(family, Shade::Base),
            text_hover: self.functional(family, Shade::Hover),
            text_active: self.functional(family, Shade::Active),
        }
    }

    /// 覆盖一个颜色 token（其余 token 原样继承）。
    #[must_use]
    pub fn with_color(mut self, token: ColorToken, color: Color) -> Self {
        self.tokens.insert(Token::Color(token), TokenValue::Color(color));
        self
    }

    /// 覆盖一个尺寸 token。
    #[must_use]
    pub fn with_shadow(mut self, token: ShadowToken, spec: ShadowSpec) -> Self {
        self.tokens.insert(Token::Shadow(token), TokenValue::Shadow(spec));
        self
    }

    pub fn with_px(mut self, token: SizeToken, value: f64) -> Self {
        self.tokens.insert(Token::Size(token), TokenValue::Px(value));
        self
    }

    /// 覆盖一个字体 token。
    #[must_use]
    pub fn with_font(mut self, token: FontToken, value: TextStyle) -> Self {
        self.tokens.insert(Token::Font(token), TokenValue::Text(value));
        self
    }
}

#[cfg(test)]
mod tests;
